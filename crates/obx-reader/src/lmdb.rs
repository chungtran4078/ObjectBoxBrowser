//! Read-only access to LMDB files (data version 1) through a memory map.
use crate::bytes::{slice, u16_at, u32_at, u64_at};
use crate::{Error, Result};
use memmap2::Mmap;
use std::{fs::File, path::Path};

const MAGIC: u32 = 0xBEEF_C0DE;
const HEADER: usize = 16;
const NO_PAGE: u64 = u64::MAX;
const PAGE_BRANCH: u16 = 0x01;
const PAGE_LEAF: u16 = 0x02;
const PAGE_OVERFLOW: u16 = 0x04;
const NODE_OVERFLOW: u16 = 0x01;
const MAX_DEPTH: u16 = 32;

pub struct Env {
    map: Mmap,
    page_size: usize,
    root: u64,
    /// Levels of the tree. Going deeper means the file is damaged and may contain a cycle.
    depth: usize,
    txn_id: u64,
}

struct Node<'a> {
    low: u16,
    high: u16,
    flags: u16,
    key: &'a [u8],
    data_at: usize,
}

impl Env {
    pub fn open(path: &Path) -> Result<Env> {
        let file = File::open(path)?;
        if file.metadata()?.len() < 8192 {
            return Err(Error::NotADatabase);
        }
        // SAFETY: callers pass a private snapshot, so no other process truncates the file.
        let map = unsafe { Mmap::map(&file)? };
        if u32_at(&map, HEADER)? != MAGIC {
            return Err(Error::NotADatabase);
        }
        let version = u32_at(&map, HEADER + 4)?;
        if version != 1 {
            return Err(Error::UnsupportedVersion(version));
        }
        // LMDB keeps the page size in the otherwise unused pad field of the free-list database.
        let page_size = u32_at(&map, HEADER + 24)? as usize;
        if !page_size.is_power_of_two() || !(512..=65536).contains(&page_size) {
            return Err(Error::Corrupt("page size"));
        }
        let meta = |page: usize| -> Result<(u64, u64, u16)> {
            let at = page * page_size + HEADER;
            if u32_at(&map, at)? != MAGIC {
                return Err(Error::Corrupt("meta page"));
            }
            Ok((u64_at(&map, at + 128)?, u64_at(&map, at + 112)?, u16_at(&map, at + 78)?))
        };
        // Two meta pages alternate between commits; the newest valid one wins.
        let (txn_id, root, depth) =
            [meta(0), meta(1)].into_iter().flatten().max().ok_or(Error::Corrupt("meta page"))?;
        if depth > MAX_DEPTH {
            return Err(Error::Corrupt("tree depth"));
        }
        Ok(Env { map, page_size, root, depth: depth as usize, txn_id })
    }

    /// ID of the last committed transaction.
    pub fn txn_id(&self) -> u64 {
        self.txn_id
    }

    pub fn cursor(&self) -> Cursor<'_> {
        Cursor { env: self, stack: Vec::with_capacity(8) }
    }

    fn page_at(&self, number: u64) -> Result<usize> {
        usize::try_from(number)
            .ok()
            .and_then(|n| n.checked_mul(self.page_size))
            .ok_or(Error::Corrupt("page number"))
    }

    /// Returns the page, whether it is a leaf, and its number of nodes.
    fn page(&self, number: u64) -> Result<(&[u8], bool, usize)> {
        let page = slice(&self.map, self.page_at(number)?, self.page_size)?;
        let (flags, lower) = (u16_at(page, 10)?, u16_at(page, 12)? as usize);
        let nodes = lower.saturating_sub(HEADER) / 2;
        if flags & (PAGE_BRANCH | PAGE_LEAF) == 0 || lower > self.page_size || nodes == 0 {
            return Err(Error::Corrupt("page header"));
        }
        Ok((page, flags & PAGE_LEAF != 0, nodes))
    }
}

fn node(page: &[u8], index: usize) -> Result<Node<'_>> {
    let at = u16_at(page, HEADER + 2 * index)? as usize;
    let key_len = u16_at(page, at + 6)? as usize;
    Ok(Node {
        low: u16_at(page, at)?,
        high: u16_at(page, at + 2)?,
        flags: u16_at(page, at + 4)?,
        key: slice(page, at + 8, key_len)?,
        data_at: at + 8 + key_len,
    })
}

impl Node<'_> {
    fn child(&self) -> u64 {
        self.low as u64 | (self.high as u64) << 16 | (self.flags as u64) << 32
    }

    fn data_len(&self) -> usize {
        self.low as usize | (self.high as usize) << 16
    }
}

/// Position in the key order. An empty stack means "no entry".
pub struct Cursor<'a> {
    env: &'a Env,
    stack: Vec<(u64, usize)>,
}

impl<'a> Cursor<'a> {
    fn push(&mut self, page: u64, index: usize) -> Result<()> {
        if self.stack.len() >= self.env.depth {
            return Err(Error::Corrupt("tree depth"));
        }
        self.stack.push((page, index));
        Ok(())
    }

    /// Go down to the first or last entry below `page`.
    fn descend(&mut self, mut number: u64, last: bool) -> Result<()> {
        loop {
            let (page, leaf, nodes) = self.env.page(number)?;
            let index = if last { nodes - 1 } else { 0 };
            self.push(number, index)?;
            if leaf {
                return Ok(());
            }
            number = node(page, index)?.child();
        }
    }

    /// Move to the first entry with a key >= `key`.
    pub fn seek(&mut self, key: &[u8]) -> Result<()> {
        self.stack.clear();
        if self.env.root == NO_PAGE {
            return Ok(());
        }
        let mut number = self.env.root;
        loop {
            let (page, leaf, nodes) = self.env.page(number)?;
            // The first key of a branch page is implicit and lower than every other key.
            let (mut low, mut high) = (usize::from(!leaf), nodes);
            while low < high {
                let middle = (low + high) / 2;
                let found = node(page, middle)?.key;
                if found < key || (!leaf && found == key) {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            if !leaf {
                self.push(number, low - 1)?;
                number = node(page, low - 1)?.child();
            } else if low < nodes {
                return self.push(number, low);
            } else {
                self.push(number, nodes - 1)?;
                return self.next();
            }
        }
    }

    /// Move to the last entry with a key < `key`.
    pub fn seek_before(&mut self, key: &[u8]) -> Result<()> {
        self.seek(key)?;
        if !self.stack.is_empty() {
            self.prev()
        } else if self.env.root == NO_PAGE {
            Ok(())
        } else {
            self.descend(self.env.root, true)
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<()> {
        self.step(true)
    }

    pub fn prev(&mut self) -> Result<()> {
        self.step(false)
    }

    fn step(&mut self, forward: bool) -> Result<()> {
        while let Some((number, index)) = self.stack.pop() {
            let (page, leaf, nodes) = self.env.page(number)?;
            let target =
                if forward { Some(index + 1).filter(|i| *i < nodes) } else { index.checked_sub(1) };
            if let Some(index) = target {
                self.push(number, index)?;
                if leaf {
                    return Ok(());
                }
                return self.descend(node(page, index)?.child(), !forward);
            }
        }
        Ok(())
    }

    pub fn key(&self) -> Result<Option<&'a [u8]>> {
        let Some(&(number, index)) = self.stack.last() else {
            return Ok(None);
        };
        let env: &'a Env = self.env;
        Ok(Some(node(env.page(number)?.0, index)?.key))
    }

    /// The value at the cursor. Large values stay on disk until their bytes are read.
    pub fn value(&self) -> Result<&'a [u8]> {
        let env: &'a Env = self.env;
        let &(number, index) = self.stack.last().ok_or(Error::Corrupt("no entry"))?;
        let (page, _, _) = env.page(number)?;
        let node = node(page, index)?;
        if node.flags & NODE_OVERFLOW == 0 {
            return slice(page, node.data_at, node.data_len());
        }
        let at = env.page_at(u64_at(page, node.data_at)?)?;
        if u16_at(slice(&env.map, at, HEADER)?, 10)? & PAGE_OVERFLOW == 0 {
            return Err(Error::Corrupt("overflow page"));
        }
        slice(&env.map, at + HEADER, node.data_len())
    }
}
