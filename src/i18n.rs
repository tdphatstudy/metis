//! The words of Metis's own screens in a second language. English text is the key: a message
//! without a translation is shown in English, so nothing can go missing.
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Vi,
}

impl Language {
    /// The name of the language in that language, for the settings row.
    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Vi => "Tiếng Việt",
        }
    }
}

static VIETNAMESE: AtomicBool = AtomicBool::new(false);

pub fn set(language: Language) {
    VIETNAMESE.store(language == Language::Vi, Ordering::Relaxed);
}

pub fn vietnamese() -> bool {
    VIETNAMESE.load(Ordering::Relaxed)
}

pub fn tr(english: &str) -> &str {
    if vietnamese() {
        lookup(english).unwrap_or(english)
    } else {
        english
    }
}

/// A string on screen without a translation would be easy to miss.
#[cfg(test)]
pub fn assert_translated(english: &str) {
    assert!(lookup(english).is_some(), "{english}");
}

fn lookup(english: &str) -> Option<&'static str> {
    WORDS
        .iter()
        .find(|(key, _)| *key == english)
        .map(|(_, value)| *value)
}

#[rustfmt::skip]
const WORDS: &[(&str, &str)] = &[
    // Hints and the address row
    ("? help | : commands | Tab links | / find | m main", "? trợ giúp | : lệnh | Tab link | / tìm | m nội dung"),
    ("Enter opens | Up/Down suggestions | Ctrl+U clear | Esc cancel", "Enter mở | Lên/Xuống gợi ý | Ctrl+U xoá | Esc huỷ"),
    ("Enter searches | Ctrl+U clear | Esc cancels", "Enter tìm | Ctrl+U xoá | Esc huỷ"),
    ("Enter opens | L direct | O new tab | Esc cancels", "Enter mở | L trực tiếp | O tab mới | Esc huỷ"),
    ("Type to filter · Up/Down select · Enter opens · Delete removes URL visits", "Gõ để lọc · Lên/Xuống chọn · Enter mở · Delete xoá lượt xem"),
    ("Enter saves (empty restores the title) | Esc cancels", "Enter lưu (để trống lấy lại tiêu đề) | Esc huỷ"),
    ("Up/Down selects | Enter edits | Esc returns", "Lên/Xuống chọn | Enter sửa | Esc quay lại"),
    ("Enter saves | Ctrl+U clear | Esc cancels", "Enter lưu | Ctrl+U xoá | Esc huỷ"),
    ("Type to filter | Up/Down select | Enter runs | Esc cancels", "Gõ để lọc | Lên/Xuống chọn | Enter chạy | Esc huỷ"),
    ("Up/Down select | c cancel | Esc close", "Lên/Xuống chọn | c huỷ tải | Esc đóng"),
    ("Up/Down select | Enter preview | Esc back", "Lên/Xuống chọn | Enter xem | Esc quay lại"),
    ("Esc back", "Esc quay lại"),
    ("Up/Down scroll | Esc returns", "Lên/Xuống cuộn | Esc quay lại"),
    ("? help", "? trợ giúp"),
    ("Address — Enter opens", "Địa chỉ — Enter mở"),
    ("Opening page", "Đang mở trang"),
    ("Ctrl+L address", "Ctrl+L địa chỉ"),
    // Status line
    ("Loaded", "Đã tải"),
    ("Bookmark saved.", "Đã lưu dấu trang."),
    ("Bookmark renamed.", "Đã đổi tên dấu trang."),
    ("Settings saved", "Đã lưu cài đặt"),
    ("Cookies cleared", "Đã xoá cookie"),
    ("Address copied to the clipboard.", "Đã chép địa chỉ."),
    ("Main content", "Nội dung chính"),
    ("Page is still loading; keys were ignored", "Trang đang tải; đã bỏ qua phím vừa gõ"),
    ("Open a page first.", "Hãy mở một trang trước."),
    ("No closed tab to reopen.", "Không có tab đã đóng."),
    ("This page does not mark its main content.", "Trang này không đánh dấu nội dung chính."),
    ("This page did not load, so it was not bookmarked.", "Trang chưa tải được nên không lưu dấu trang."),
    ("Skipped to the main content · g for the top of the page", "Đã nhảy tới nội dung chính · g về đầu trang"),
    // Settings
    ("Settings", "Cài đặt"),
    ("Edit setting", "Sửa cài đặt"),
    ("Browsing", "Duyệt web"),
    ("Appearance", "Giao diện"),
    ("Privacy and security", "Riêng tư và bảo mật"),
    ("Resources", "Tài nguyên"),
    ("Data and input", "Dữ liệu và thao tác"),
    ("Homepage", "Trang chủ"),
    ("(home screen)", "(màn hình chính)"),
    ("Search URL", "URL tìm kiếm"),
    ("Theme", "Chủ đề"),
    ("ASCII borders", "Viền ASCII"),
    ("JavaScript", "JavaScript"),
    ("Online search suggestions", "Gợi ý tìm kiếm trực tuyến"),
    ("Suggestion URL", "URL gợi ý"),
    ("Resource preset", "Mức tài nguyên"),
    ("active", "đang dùng"),
    ("Clear all cookies and site data", "Xoá toàn bộ cookie và dữ liệu trang"),
    ("Clear browsing history", "Xoá lịch sử duyệt"),
    ("Clear the whole history? Enter includes past sessions, h keeps them", "Xoá lịch sử? Enter xoá cả phiên cũ, h giữ phiên cũ"),
    ("Cookies and site data cleared", "Đã xoá cookie và dữ liệu trang"),
    ("History cleared", "Đã xoá lịch sử"),
    ("Clear all cookies: sites will sign you out. Enter confirms", "Xoá cookie sẽ đăng xuất các trang. Enter xác nhận"),
    ("Mouse", "Chuột"),
    ("Language", "Ngôn ngữ"),
    ("on", "bật"),
    ("off", "tắt"),
    ("Opened at start. Leave empty for the home screen.", "Mở khi khởi động. Để trống để dùng màn hình chính."),
    ("Words typed in the address box go here, in place of {query}.", "Từ khoá gõ ở ô địa chỉ được đưa vào {query}."),
    ("Auto keeps the terminal's colors.", "Auto giữ màu của terminal."),
    ("For terminals and fonts without line-drawing characters.", "Cho terminal hoặc font không có ký tự vẽ khung."),
    ("Page scripts run inside the sandbox.", "Script của trang chạy trong sandbox."),
    ("When on, what you type in the address box is sent to the provider.", "Khi bật, nội dung gõ ở ô địa chỉ được gửi cho nhà cung cấp."),
    ("OpenSearch JSON endpoint, without your cookies.", "Endpoint JSON OpenSearch, không gửi cookie."),
    ("Heavy pages", "Trang nặng"),
    (
        "Off shows their descriptions and saves data. For pages opened from now on.",
        "Tắt thì chỉ hiện mô tả và đỡ tốn mạng. Áp dụng cho trang mở từ giờ.",
    ),
    ("Pictures", "Hình ảnh"),
    ("Playing the first 30 s, silent · Space pauses · p with sound in mpv", "Phát 30 giây đầu, không tiếng · Space tạm dừng · p mở mpv có tiếng"),
    ("Loading video… · Esc stops", "Đang tải video… · Esc để dừng"),
    ("Video stopped", "Đã dừng video"),
    ("Page still loading", "Trang đang tải"),
    (
        "The page did not finish loading · r reloads",
        "Trang chưa tải xong · r để tải lại",
    ),
    ("Window closed · its text is at the end of the page", "Đã đóng cửa sổ · nội dung của nó nằm cuối trang"),
    ("Pictures in pages", "Ảnh ngay trong trang"),
    ("Data saver", "Tiết kiệm dữ liệu"),
    (
        "Reduces traffic from inline pictures, suggestions and automatic resource expansion.",
        "Giảm lưu lượng từ ảnh trong trang, gợi ý và tự động tăng ngân sách.",
    ),
    ("Larger budget when needed", "Tự tăng ngân sách khi cần"),
    ("A page too large for Standard loads with the Expanded budget.", "Trang quá lớn cho Standard sẽ được tải với ngân sách Expanded."),
    ("Loading again with a larger budget", "Đang tải lại với ngân sách lớn hơn"),
    ("Expanded loads larger sites and uses more memory. Reopen the profile.", "Expanded tải trang lớn hơn, tốn RAM hơn. Mở lại hồ sơ."),
    ("Removes cookies, stored site data and sign-ins of this profile.", "Xoá cookie, dữ liệu trang và đăng nhập của hồ sơ này."),
    ("Keeps bookmarks and open tabs. You can also keep earlier sessions.", "Giữ dấu trang và tab đang mở. Có thể giữ cả phiên cũ."),
    ("Click and scroll. Hold Shift to select text while on.", "Bấm và cuộn. Giữ Shift để bôi đen chữ."),
    ("Language of menus and messages.", "Ngôn ngữ của menu và thông báo."),
    // Sign-in, addresses and bookmark files
    ("Not secure", "Không an toàn"),
    ("Resend form after sign-in?", "Gửi lại biểu mẫu sau khi đăng nhập?"),
    ("This may repeat an action.", "Thao tác có thể bị lặp lại."),
    ("Enter resends form | Esc cancels", "Enter gửi lại biểu mẫu | Esc huỷ"),
    ("Page changed. Sign-in cancelled.", "Trang đã thay đổi. Đã huỷ đăng nhập."),
    ("Upload file · absolute path · 4 MiB maximum", "Tải tệp lên · đường dẫn tuyệt đối · tối đa 4 MiB"),
    ("Send file?", "Gửi tệp?"),
    ("y sends · Esc cancels", "y gửi · Esc huỷ"),
    ("Upload cancelled", "Đã huỷ tải tệp lên"),
    ("Upload blocked by form policy", "Chính sách biểu mẫu chặn tải tệp lên"),
    ("Warning: unencrypted HTTP", "Cảnh báo HTTP không mã hoá"),
    ("Enter reviews | Ctrl+U clear | Esc cancels", "Enter xem lại | Ctrl+U xoá | Esc huỷ"),
    ("Sign in to", "Đăng nhập vào"),
    ("The site says", "Trang ghi"),
    ("User name", "Tên đăng nhập"),
    ("Password", "Mật khẩu"),
    ("The server did not accept that name or password.", "Máy chủ không chấp nhận tên hoặc mật khẩu đó."),
    ("This connection is not encrypted: others can read the password.", "Kết nối không mã hoá: người khác có thể đọc mật khẩu."),
    ("Kept in memory until Metis ends, for this site only.", "Chỉ giữ trong bộ nhớ tới khi thoát, cho riêng trang này."),
    ("Not signed in · r asks again", "Chưa đăng nhập · r để hỏi lại"),
    ("Tab next field | Enter signs in | Esc cancels", "Tab ô tiếp | Enter đăng nhập | Esc huỷ"),
    ("Enter imports the HTML file | Ctrl+U clear | Esc cancels", "Enter nhập tệp HTML | Ctrl+U xoá | Esc huỷ"),
    ("Bookmark file", "Tệp dấu trang"),
    ("No tab with that number", "Không có tab mang số đó"),
    // Command list
    ("Copy link address  (c)", "Chép địa chỉ link  (c)"),
    ("Export bookmarks to HTML  (W)", "Xuất dấu trang ra HTML  (W)"),
    ("Import bookmarks from HTML  (I)", "Nhập dấu trang từ HTML  (I)"),
    ("Command", "Lệnh"),
    ("No matching command", "Không có lệnh phù hợp"),
    ("Open address or search  (Ctrl+L)", "Mở địa chỉ hoặc tìm kiếm  (Ctrl+L)"),
    ("New tab  (Ctrl+T)", "Tab mới  (Ctrl+T)"),
    ("Close tab  (Ctrl+W)", "Đóng tab  (Ctrl+W)"),
    ("Reopen closed tab  (u)", "Mở lại tab đã đóng  (u)"),
    ("Restore last session  (F9)", "Khôi phục phiên trước  (F9)"),
    ("Back  (Alt+Left)", "Quay lại  (Alt+Left)"),
    ("Forward  (Alt+Right)", "Tiến tới  (Alt+Right)"),
    ("Reload  (r)", "Tải lại  (r)"),
    ("Home  (H)", "Màn hình chính  (H)"),
    ("Find in page  (/)", "Tìm trong trang  (/)"),
    ("Jump to main content  (m)", "Đến nội dung chính  (m)"),
    ("Reader view  (R)", "Chế độ đọc  (R)"),
    ("Add bookmark  (b)", "Thêm dấu trang  (b)"),
    ("Bookmarks  (B)", "Dấu trang  (B)"),
    ("History  (h)", "Lịch sử  (h)"),
    ("Downloads  (F7)", "Tệp tải về  (F7)"),
    ("Save page file  (D)", "Lưu tệp trang  (D)"),
    ("Save page as Markdown  (S)", "Lưu trang dạng Markdown  (S)"),
    ("Copy address  (y)", "Chép địa chỉ  (y)"),
    ("Copy page text  (Y)", "Chép nội dung trang  (Y)"),
    ("Images in page  (i)", "Ảnh trong trang  (i)"),
    ("Videos in page  (v)", "Video trong trang  (v)"),
    ("Page diagnostics  (F8)", "Chẩn đoán trang  (F8)"),
    ("Settings  (s)", "Cài đặt  (s)"),
    ("Always use Expanded for this site  (X)", "Luôn dùng Expanded cho trang này  (X)"),
    ("Keyboard help  (?)", "Trợ giúp phím  (?)"),
    ("Quit  (q)", "Thoát  (q)"),
    // Help
    ("Metis keys · Esc, q, ? or F1 closes · Up/Down scroll", "Phím Metis · Esc, q, ? hoặc F1 đóng · Lên/Xuống cuộn"),
    ("address or search", "địa chỉ / tìm kiếm"),
    ("new tab", "tab mới"),
    ("close tab", "đóng tab"),
    ("reopen closed tab", "mở lại tab đã đóng"),
    ("next tab / tab by number", "tab sau / theo số"),
    ("restore last session", "khôi phục phiên trước"),
    ("back / forward", "quay lại / tiến"),
    ("reload / home", "tải lại / màn chính"),
    ("scroll a line", "cuộn một dòng"),
    ("page down / up", "trang xuống / lên"),
    ("half a page", "nửa trang"),
    ("top / bottom", "đầu / cuối trang"),
    ("scroll sideways", "cuộn ngang"),
    ("find, next, previous", "tìm, sau, trước"),
    ("prev / next heading", "tiêu đề trước / sau"),
    ("main content", "nội dung chính"),
    ("reader / full page", "chế độ đọc / đầy đủ"),
    ("next / previous link", "link sau / trước"),
    ("follow link, edit", "mở link, sửa ô"),
    ("open link by number", "mở link theo số"),
    ("direct link / new tab", "mở trực tiếp / tab mới"),
    ("Open link directly  (L)", "Mở link trực tiếp  (L)"),
    ("Only plain links open directly.", "Chỉ mở trực tiếp được liên kết thông thường."),
    ("add / list bookmarks", "thêm / xem dấu trang"),
    ("rename/remove bookmark", "đổi tên/xoá dấu trang"),
    ("history", "lịch sử"),
    ("downloads", "tệp tải về"),
    ("save link / page file", "lưu link / tệp trang"),
    ("save as Markdown", "lưu Markdown"),
    ("copy address/text/link", "chép địa chỉ/chữ/link"),
    ("images / videos", "ảnh / video"),
    ("play in mpv / here", "phát bằng mpv / tại đây"),
    ("forms", "biểu mẫu"),
    ("page diagnostics", "chẩn đoán trang"),
    ("settings", "cài đặt"),
    ("Expanded now / site", "Expanded ngay / cho trang"),
    ("command list", "danh sách lệnh"),
    ("this help", "trợ giúp này"),
    ("quit", "thoát"),
    ("select text (mouse)", "bôi đen chữ (chuột)"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_listed_once_and_translated() {
        for (index, (key, value)) in WORDS.iter().enumerate() {
            assert!(!value.is_empty(), "{key}");
            assert!(
                WORDS[..index].iter().all(|(other, _)| other != key),
                "{key}"
            );
        }
    }

    #[test]
    fn everything_the_keymap_shows_has_a_translation() {
        for binding in crate::browser::keymap::BINDINGS {
            if !binding.help.is_empty() {
                assert!(lookup(binding.help).is_some(), "{}", binding.help);
            }
            if let Some((name, ..)) = binding.command {
                assert!(lookup(name).is_some(), "{name}");
            }
        }
    }
}
