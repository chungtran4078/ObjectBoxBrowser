import { language } from "./index";

/**
 * Messages of the Rust side, which are in English, in the order vi, zh, ru, ja. `{}` stands for a
 * value. The messages of SQLite itself and of the system are not listed and stay as they are.
 */
export const ERRORS: Record<string, [string, string, string, string]> = {
  "This entity does not exist.": [
    "Entity này không tồn tại.", "此实体不存在。", "Такой сущности нет.", "このエンティティは存在しません。",
  ],
  "This column does not exist.": [
    "Cột này không tồn tại.", "此列不存在。", "Такого столбца нет.", "この列は存在しません。",
  ],
  "This file is closed.": ["File này đã đóng.", "此文件已关闭。", "Этот файл закрыт.", "このファイルは閉じられています。"],
  "Run the query first.": [
    "Hãy chạy truy vấn trước.", "请先运行查询。", "Сначала выполните запрос.", "先にクエリを実行してください。",
  ],
  "This query returns other rows each time it runs.": [
    "Truy vấn này trả về các dòng khác nhau mỗi lần chạy.",
    "此查询每次运行都会返回不同的行。",
    "Этот запрос при каждом запуске возвращает другие строки.",
    "このクエリは実行するたびに異なる行を返します。",
  ],
  "The rows are still loading. Try again when they are complete.": [
    "Các dòng vẫn đang tải. Hãy thử lại khi tải xong.",
    "行仍在加载。请在加载完成后重试。",
    "Строки ещё загружаются. Повторите, когда загрузка завершится.",
    "行を読み込み中です。完了してからもう一度お試しください。",
  ],
  "Choose a file name.": [
    "Hãy chọn tên file.", "请选择文件名。", "Выберите имя файла.", "ファイル名を指定してください。",
  ],
  "This is more than 10 MB. Export it to a file instead.": [
    "Nội dung lớn hơn 10 MB. Hãy xuất ra file.",
    "内容超过 10 MB。请改为导出到文件。",
    "Это больше 10 МБ. Экспортируйте данные в файл.",
    "10 MB を超えています。ファイルに書き出してください。",
  ],
  "{} was not found.": ["Không tìm thấy {}.", "找不到 {}。", "Не найдено: {}.", "{} が見つかりません。"],
  "Something went wrong inside the app. Try again.": [
    "App gặp lỗi bên trong. Hãy thử lại.",
    "应用内部出现问题。请重试。",
    "Внутренняя ошибка приложения. Повторите попытку.",
    "アプリ内部で問題が発生しました。もう一度お試しください。",
  ],
  "The app's history was damaged and starts empty. The old file was kept as {}.": [
    "Lịch sử của app bị hỏng nên được tạo lại từ đầu. File cũ được giữ tại {}.",
    "应用的历史记录已损坏，现从空白开始。旧文件保留为 {}。",
    "История приложения была повреждена и начата заново. Старый файл сохранён как {}.",
    "アプリの履歴が破損していたため、空の状態から始めます。古いファイルは {} に残しました。",
  ],
  "The file keeps changing. Stop the app that writes to it and try again.": [
    "File liên tục thay đổi. Hãy dừng app đang ghi vào file rồi thử lại.",
    "文件不断变化。请停止正在写入它的应用，然后重试。",
    "Файл постоянно изменяется. Остановите приложение, которое в него пишет, и повторите попытку.",
    "ファイルが変更され続けています。書き込んでいるアプリを停止してから、もう一度お試しください。",
  ],
  "Not enough disk space. Opening this file needs {} MB for a temporary copy.": [
    "Không đủ dung lượng đĩa. Mở file này cần {} MB cho bản sao tạm.",
    "磁盘空间不足。打开此文件需要 {} MB 存放临时副本。",
    "Недостаточно места на диске. Для временной копии этого файла нужно {} МБ.",
    "ディスクの空き容量が足りません。このファイルを開くには、一時コピー用に {} MB 必要です。",
  ],
  "This folder does not exist any more.": [
    "Thư mục này không còn tồn tại.", "此文件夹已不存在。", "Этой папки больше нет.", "このフォルダはもう存在しません。",
  ],
  "Enter true or false.": [
    "Hãy nhập true hoặc false.", "请输入 true 或 false。", "Введите true или false.", "true または false を入力してください。",
  ],
  "Bytes cannot be compared.": [
    "Không thể so sánh dữ liệu byte.", "无法比较字节数据。", "Байты нельзя сравнивать.", "バイト列は比較できません。",
  ],
  '"{}" is not a number.': ['"{}" không phải là số.', "“{}”不是数字。", "«{}» не является числом.", "「{}」は数値ではありません。"],
  "cannot read the file: {}": [
    "Không đọc được file: {}", "无法读取文件：{}", "Не удаётся прочитать файл: {}", "ファイルを読み取れません：{}",
  ],
  "this is not an ObjectBox database": [
    "Đây không phải là database ObjectBox.",
    "这不是 ObjectBox 数据库。",
    "Это не база данных ObjectBox.",
    "ObjectBox データベースではありません。",
  ],
  "database version {} is not supported": [
    "Không hỗ trợ database phiên bản {}.",
    "不支持数据库版本 {}。",
    "Версия базы данных {} не поддерживается.",
    "データベースのバージョン {} には対応していません。",
  ],
  "the database is damaged: {}": [
    "Database bị hỏng: {}", "数据库已损坏：{}", "База данных повреждена: {}", "データベースが破損しています：{}",
  ],
  "only SELECT and UPDATE are possible here": [
    "Ở đây chỉ chạy được SELECT và UPDATE.",
    "此处只能运行 SELECT 和 UPDATE。",
    "Здесь можно выполнять только SELECT и UPDATE.",
    "ここで実行できるのは SELECT と UPDATE だけです。",
  ],
  "one UPDATE can change at most {} records": [
    "Một lệnh UPDATE chỉ thay đổi được tối đa {} bản ghi.",
    "一条 UPDATE 最多可更改 {} 条记录。",
    "Одна команда UPDATE может изменить не более {} записей.",
    "1 回の UPDATE で変更できるレコードは {} 件までです。",
  ],
  "The new values are too large. Change fewer records at once.": [
    "Các giá trị mới quá lớn. Hãy thay đổi ít bản ghi hơn mỗi lần.",
    "新值过大。请减少每次更改的记录数。",
    "Новые значения слишком велики. Изменяйте меньше записей за раз.",
    "新しい値が大きすぎます。一度に変更するレコードを減らしてください。",
  ],
  "Write bytes as x'0aff'.": [
    "Hãy viết byte theo dạng x'0aff'.",
    "请将字节写成 x'0aff' 的形式。",
    "Записывайте байты в виде x'0aff'.",
    "バイト列は x'0aff' の形で書いてください。",
  ],
  "Bytes do not fit into this field.": [
    "Trường này không chứa được dữ liệu byte.",
    "此字段不能存放字节数据。",
    "Байты нельзя записать в это поле.",
    "このフィールドにはバイト列を入れられません。",
  ],
  "run one statement at a time": [
    "Mỗi lần chỉ chạy một câu lệnh.",
    "一次只能运行一条语句。",
    "Выполняйте по одной инструкции за раз.",
    "一度に実行できる文は 1 つです。",
  ],
  "This record does not exist.": [
    "Bản ghi này không tồn tại.",
    "此记录不存在。",
    "Такой записи нет.",
    "このレコードは存在しません。",
  ],
  "Records of {} cannot be changed.": [
    "Không thể thay đổi bản ghi của {}.",
    "无法更改 {} 的记录。",
    "Записи {} нельзя изменить.",
    "{} のレコードは変更できません。",
  ],
  "ObjectBox assigns the IDs of this entity.": [
    "ObjectBox tự cấp ID cho entity này.",
    "此实体的 ID 由 ObjectBox 分配。",
    "Идентификаторы этой сущности назначает ObjectBox.",
    "このエンティティの ID は ObjectBox が割り当てます。",
  ],
  "This record has a field of an unknown type.": [
    "Bản ghi này có trường thuộc kiểu chưa biết.",
    "此记录有未知类型的字段。",
    "В этой записи есть поле неизвестного типа.",
    "このレコードには不明な型のフィールドがあります。",
  ],
  "This field cannot be edited.": [
    "Không thể sửa trường này.",
    "无法编辑此字段。",
    "Это поле нельзя изменить.",
    "このフィールドは編集できません。",
  ],
  "Enter a whole number from {} to {}.": [
    "Hãy nhập số nguyên từ {} đến {}.",
    "请输入 {} 到 {} 之间的整数。",
    "Введите целое число от {} до {}.",
    "{} から {} までの整数を入力してください。",
  ],
  "Enter a number.": [
    "Hãy nhập một số.",
    "请输入数字。",
    "Введите число.",
    "数値を入力してください。",
  ],
  "Enter the ID of a record, or 0 for none.": [
    "Hãy nhập ID của một bản ghi, hoặc 0 nếu không có.",
    "请输入记录的 ID，没有则输入 0。",
    "Введите идентификатор записи или 0, если её нет.",
    "レコードの ID を入力してください。なしの場合は 0 です。",
  ],
  "Enter a list such as {}.": [
    "Hãy nhập danh sách, ví dụ {}.",
    "请输入列表，例如 {}。",
    "Введите список, например {}.",
    "{} のようなリストを入力してください。",
  ],
  "Enter bytes as pairs of hexadecimal digits, such as 0a ff.": [
    "Hãy nhập byte theo cặp chữ số thập lục phân, ví dụ 0a ff.",
    "请以成对的十六进制数字输入字节，例如 0a ff。",
    "Введите байты парами шестнадцатеричных цифр, например 0a ff.",
    "0a ff のように、2 桁の 16 進数でバイトを入力してください。",
  ],
  "The new record cannot be read back. Nothing was changed.": [
    "Không đọc lại được bản ghi mới. Chưa có gì bị thay đổi.",
    "无法读回新记录。未进行任何更改。",
    "Новую запись не удаётся прочитать. Ничего не изменено.",
    "新しいレコードを読み戻せません。何も変更されていません。",
  ],
  "Apply at most {} changes at once.": [
    "Mỗi lần chỉ ghi tối đa {} thay đổi.",
    "一次最多写入 {} 项更改。",
    "За один раз можно записать не более {} изменений.",
    "一度に書き込める変更は {} 件までです。",
  ],
  "The same record is changed twice.": [
    "Một bản ghi bị thay đổi hai lần.",
    "同一条记录被更改了两次。",
    "Одна и та же запись изменена дважды.",
    "同じレコードが二重に変更されています。",
  ],
  "The folder of this file is missing.": [
    "Không tìm thấy thư mục của file này.",
    "此文件所在的文件夹不存在。",
    "Папка этого файла отсутствует.",
    "このファイルのフォルダが見つかりません。",
  ],
  "This file is write-protected. Save the changes as a copy.": [
    "File này bị chặn ghi. Hãy lưu thay đổi thành bản sao.",
    "此文件受写保护。请将更改保存为副本。",
    "Файл защищён от записи. Сохраните изменения в копию.",
    "このファイルは書き込み禁止です。変更をコピーとして保存してください。",
  ],
  "Choose another file name for the copy.": [
    "Hãy chọn tên khác cho bản sao.",
    "请为副本选择其他文件名。",
    "Выберите для копии другое имя файла.",
    "コピーには別のファイル名を指定してください。",
  ],
  "The file changed since it was opened. Reload it first.": [
    "File đã thay đổi từ khi được mở. Hãy tải lại trước.",
    "文件自打开后已发生变化。请先重新加载。",
    "Файл изменился после открытия. Сначала перезагрузите его.",
    "ファイルは開いた後に変更されました。先に再読み込みしてください。",
  ],
  "The structure of {} changed since the file was opened. Reload it first.": [
    "Cấu trúc của {} đã thay đổi từ khi mở file. Hãy tải lại trước.",
    "{} 的结构自文件打开后已发生变化。请先重新加载。",
    "Структура {} изменилась после открытия файла. Сначала перезагрузите его.",
    "{} の構造はファイルを開いた後に変更されました。先に再読み込みしてください。",
  ],
  "Another record has the same unique value, and saving this one would delete it.": [
    "Một bản ghi khác có cùng giá trị duy nhất, và lưu bản ghi này sẽ xóa nó.",
    "另一条记录具有相同的唯一值，保存此记录会将其删除。",
    "У другой записи такое же уникальное значение, и сохранение этой записи удалило бы её.",
    "別のレコードが同じ一意の値を持っており、保存するとそのレコードが削除されます。",
  ],
  "{} must be unique, and another record has this value.": [
    "{} phải là duy nhất, nhưng một bản ghi khác đã có giá trị này.",
    "{} 必须唯一，但另一条记录已有此值。",
    "Значение {} должно быть уникальным, но оно уже есть у другой записи.",
    "{} は一意でなければなりませんが、別のレコードがこの値を持っています。",
  ],
  "The database has reached its size limit. Nothing was changed.": [
    "Database đã đạt giới hạn dung lượng. Chưa có gì bị thay đổi.",
    "数据库已达到大小上限。未进行任何更改。",
    "База данных достигла предельного размера. Ничего не изменено.",
    "データベースがサイズの上限に達しました。何も変更されていません。",
  ],
  "The file changed while it was backed up. Try again.": [
    "File thay đổi trong lúc sao lưu. Hãy thử lại.",
    "备份时文件发生了变化。请重试。",
    "Файл изменился во время резервного копирования. Повторите попытку.",
    "バックアップ中にファイルが変更されました。もう一度お試しください。",
  ],
  "This is a backup. Save the changes as a copy.": [
    "Đây là bản sao lưu. Hãy lưu thay đổi thành bản sao.",
    "这是备份。请将更改保存为副本。",
    "Это резервная копия. Сохраните изменения в копию.",
    "これはバックアップです。変更をコピーとして保存してください。",
  ],
  "The backup cannot be read.": [
    "Không đọc được bản sao lưu.",
    "无法读取备份。",
    "Не удаётся прочитать резервную копию.",
    "バックアップを読み取れません。",
  ],
  "This backup does not exist any more.": [
    "Bản sao lưu này không còn tồn tại.",
    "此备份已不存在。",
    "Этой резервной копии больше нет.",
    "このバックアップはもう存在しません。",
  ],
  "Not enough disk space. The copy needs {} MB.": [
    "Không đủ dung lượng đĩa. Bản sao cần {} MB.",
    "磁盘空间不足。副本需要 {} MB。",
    "Недостаточно места на диске. Для копии нужно {} МБ.",
    "ディスクの空き容量が足りません。コピーには {} MB 必要です。",
  ],
  "Choose an ObjectBox library first.": [
    "Hãy chọn thư viện ObjectBox trước.",
    "请先选择 ObjectBox 库。",
    "Сначала выберите библиотеку ObjectBox.",
    "先に ObjectBox ライブラリを選択してください。",
  ],
  "This file is not an ObjectBox library.": [
    "File này không phải là thư viện ObjectBox.",
    "此文件不是 ObjectBox 库。",
    "Этот файл не является библиотекой ObjectBox.",
    "このファイルは ObjectBox ライブラリではありません。",
  ],
  "The library cannot be loaded: {}": [
    "Không tải được thư viện: {}",
    "无法加载该库：{}",
    "Не удаётся загрузить библиотеку: {}",
    "ライブラリを読み込めません：{}",
  ],
  "Version {} of the ObjectBox library is not supported. Use version 4 or 5.": [
    "Không hỗ trợ thư viện ObjectBox phiên bản {}. Hãy dùng phiên bản 4 hoặc 5.",
    "不支持 {} 版本的 ObjectBox 库。请使用版本 4 或 5。",
    "Версия {} библиотеки ObjectBox не поддерживается. Используйте версию 4 или 5.",
    "ObjectBox ライブラリのバージョン {} には対応していません。バージョン 4 または 5 を使用してください。",
  ],
  "The path contains unusual characters.": [
    "Đường dẫn chứa ký tự không hỗ trợ.",
    "路径包含不支持的字符。",
    "Путь содержит неподдерживаемые символы.",
    "パスに使用できない文字が含まれています。",
  ],
  "Unknown error of the ObjectBox library": [
    "Lỗi không xác định của thư viện ObjectBox",
    "ObjectBox 库发生未知错误",
    "Неизвестная ошибка библиотеки ObjectBox",
    "ObjectBox ライブラリの不明なエラー",
  ],
};

const ORDER = ["vi", "zh", "ru", "ja"] as const;

/** A message of the Rust side in the current language. */
export function translateError(message: string): string {
  if (language === "en") return message;
  const column = ORDER.indexOf(language);
  const known = Object.hasOwn(ERRORS, message) && ERRORS[message];
  if (known) return known[column];
  for (const [text, translated] of Object.entries(ERRORS)) {
    const parts = text.split("{}");
    if (parts.length < 2 || !message.startsWith(parts[0])) continue;
    const pattern = parts.map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("([^]*?)");
    const values = new RegExp(`^${pattern}$`).exec(message)?.slice(1);
    // Every language names the values in the same order.
    if (values) return translated[column].replace(/\{\}/g, () => values.shift() ?? "");
  }
  // The name of an entity can come before the reason.
  const [, name, reason] = /^([\w$]+): (.+)$/s.exec(message) ?? [];
  return name ? `${name}: ${translateError(reason)}` : message;
}
