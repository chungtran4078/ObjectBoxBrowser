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
  "only queries that read data are allowed": [
    "Chỉ được chạy truy vấn đọc dữ liệu.",
    "只允许读取数据的查询。",
    "Разрешены только запросы на чтение данных.",
    "データを読み取るクエリのみ実行できます。",
  ],
  "run one statement at a time": [
    "Mỗi lần chỉ chạy một câu lệnh.",
    "一次只能运行一条语句。",
    "Выполняйте по одной инструкции за раз.",
    "一度に実行できる文は 1 つです。",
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
    const [before, after] = text.split("{}");
    if (after === undefined || message.length < before.length + after.length) continue;
    if (!message.startsWith(before) || !message.endsWith(after)) continue;
    const value = message.slice(before.length, message.length - after.length);
    return translated[column].replace("{}", () => value);
  }
  // The name of an entity can come before the reason.
  const [, name, reason] = /^([\w$]+): (.+)$/s.exec(message) ?? [];
  return name ? `${name}: ${translateError(reason)}` : message;
}
