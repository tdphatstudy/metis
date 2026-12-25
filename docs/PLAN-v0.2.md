# Metis v0.2: kế hoạch sửa tận gốc để duyệt web bình thường trong terminal

## 1. Context

Người dùng cần một trình duyệt cho máy không có GUI. Sau nhiều tháng và nhiều AI cùng làm, Metis vẫn sai bố cục, chậm, và nhiều trang lớn trắng trơn. Kế hoạch này dành cho model cỡ Sonnet thực thi từng task, có reviewer mạnh hơn (Opus hoặc người dùng) duyệt cuối mỗi giai đoạn.

**Người dùng đã chốt (25/12/2026):**
- Viết lại phần bố cục bằng cây khung (box tree), dùng thư viện Rust `taffy`. Bản cũ chạy song song tới khi bản mới có điểm đo tốt hơn.
- Phải tốt ở cả 4 nhóm trang: tin/tài liệu, lập trình, mạng xã hội/video, mua sắm.
- Phải tốt ở cả 4 môi trường: Windows Terminal (WSL), SSH, console Linux thuần, Kitty/Ghostty/WezTerm.
- Script đọc được cookie không gắn HttpOnly; cookie HttpOnly luôn được giấu.

### Vì sao làm mãi chưa tốt

| Gốc rễ | Bằng chứng trong repo | Giai đoạn sửa |
|---|---|---|
| Không có bước tính vị trí khung. `Layout::walk` (`crates/metis-engine/src/engine.rs`) vừa đi DOM vừa in chữ theo dòng; flex, grid, float, popup, bảng đều là mảnh vá riêng | `flex.rs`, `grid.rs`, `fragment.rs`, `fixed.rs`, `postprocess.rs` đầy luật đặc biệt; sửa trang này lệch trang kia | M2, M3 |
| Không có chuẩn khách quan. `tests/render_quality.py` chỉ đếm triệu chứng (dòng trống, số từ), không biết trang thật trông ra sao | 4/41 trang đang lệch baseline mà không rõ là tốt hay xấu | M0 |
| Không nhìn thấy lỗi của trang: `console.*` là hàm rỗng (`runtime/dom.js:2245`), `--dump` chỉ báo "no readable content" | Shopee, Discord, YouTube search trắng mà không có lý do | M0 |
| Người đọc phải chờ hết script mới thấy chữ: `src/network/render.rs` tải toàn bộ CSS và JS, chạy script, rồi mới trả trang | uctalent.io/jobs: HTML về sau 0,5 s nhưng ra trang sau khoảng 3 s | M1 |
| Script không biết kích thước thật: khung không có kích thước ghi rõ trong CSS báo 0×0, `IntersectionObserver` luôn báo "đang thấy" | Chú thích "layout-free answer" ở `runtime/dom.js` | M4 |

### Hiện trạng đo ngày 25/12/2026 (`--dump --width 120 --resource-mode expanded`)

- **Có nội dung nhưng bố cục lộn xộn:** vnexpress, tiki, thegioididong, reddit, amazon, uctalent, Hacker News, GitHub.
- **Trắng hoặc gần trắng:** shopee, discord.com/login, kết quả tìm kiếm YouTube, lazada (chỉ 3 từ).
- **Máy chủ chặn bot:** stackoverflow (Cloudflare 403), google search, booking (trang kiểm tra). **Không vượt chặn; chỉ báo rõ.**
- **Mạng của máy này không tới được:** bbc.com và medium.com. `curl` cũng lỗi, nên không phải lỗi engine.
- **CI của `ae9e3ec`:** lúc viết kế hoạch vẫn đang chạy, chưa có kết quả.
- **Chưa đo được:** so với Chrome, vì máy thiếu `libasound.so.2`. Đó là việc đầu tiên của M0.

### Kết quả mong muốn
Mở 20 trang ở mục 7 thì đọc được, bấm được, đúng thứ tự và vị trí tương đối như Chrome. Chữ đầu tiên hiện sớm, trang lỗi nói rõ lý do, và mỗi thay đổi có điểm số chứng minh.

---

## 2. Luật cho mọi AI thực thi (đọc trước mỗi task)

1. Đọc `AGENTS.md`, mục 2–3 của file này và đúng task được giao. Không làm task khác.
2. **Cấm vá theo trang:** không có tên miền, class hay id của trang cụ thể trong `src/` và `crates/*/src/`. Lỗi trên một trang phải rút thành trường hợp CSS/DOM tổng quát, có HTML tối thiểu trong test.
3. **Cấm làm đẹp số liệu:** không sửa baseline, không nới ngưỡng, không `#[ignore]`, không xóa test. Nếu thấy cần, dừng và báo reviewer.
4. **Test trước, code sau:** viết test đang đỏ, sửa cho xanh, thêm ít nhất một ca lỗi hoặc giới hạn (quá lớn, sai cú pháp, lồng sâu).
5. **An toàn giữ nguyên:** HTML/CSS/JS/ảnh lạ chỉ được xử lý trong worker sandbox; mạng, cookie và profile chỉ ở broker. Sandbox lỗi thì dừng, không có đường chạy ngoài sandbox. Dữ liệu từ worker là không tin cậy, nên trường mới phải có giới hạn và được kiểm tra trong `Page::validate`.
6. Không đọc hay lưu bytecode QuickJS từ đĩa. Bytecode do worker không tin cậy tạo ra có thể phá bộ nhớ, nên bỏ ý tưởng này trong `docs/PLAN-web-compat.md`.
7. Không sửa `crates/metis-engine/src/runtime/vendor/`. Không thêm dependency ngoài `taffy` khi chưa được duyệt.
8. Danh tính vẫn là `Metis/…`. Không giả làm Chrome, không vượt CAPTCHA.
9. Mỗi task một commit cục bộ trên nhánh của giai đoạn. **Push, mở PR, merge: chỉ khi người dùng bảo.** `gh` trên máy này không phải GitHub CLI; xem CI bằng `curl` tới API công khai.
10. **Dừng và báo** khi: sửa 2 lần vẫn đỏ; phải đổi sandbox, giới hạn bộ nhớ hoặc giao thức ngoài mô tả; điểm một trang giảm quá 3 mà không giải thích được; hoặc mô tả task không khớp code thật.
11. Cập nhật `docs/COMPATIBILITY.md` khi hành vi đổi và `docs/IMPLEMENTATION.md` khi có bằng chứng. Không ghi "xong" từ một test hẹp hơn yêu cầu.

**Kiểm tra bắt buộc trước mỗi commit** (tối đa 3 việc nặng cùng lúc; máy 6 nhân, 6 GB RAM):
```
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
cargo build --locked                                      # các bài PTY chạy target/debug/metis
python3 tests/startup.py && python3 tests/browsing.py      # khi đụng TUI
python3 tests/security_browser.py                          # khi đụng sandbox, mạng, giao thức
scripts/dev.sh corpus                                      # khi đụng CSS, bố cục, DOM
python3 tests/layout_score.py run                          # như trên, có từ task 0.3
```

**Corpus đã lệch từ trước:** tại `ae9e3ec`, ycombinator, nodejs, tailwind và devto đã bị đánh dấu so với baseline, nên `scripts/dev.sh corpus` trả mã lỗi ngay cả khi bạn chưa sửa gì. Chạy nó một lần **trước** khi sửa, giữ lại kết quả, rồi so sau khi sửa: chỉ dòng mới hoặc số xấu hơn mới là lỗi của task. Không sửa baseline.

**Mẫu báo cáo cuối task:** đã đổi gì (file) · test mới · điểm trước/sau của trang thay đổi · phần chưa làm hoặc chưa kiểm tra.

---

## 3. Kiến trúc đích của phần bố cục

```
HTML/snapshot + CSS → css::Style (đã có) → cây khung → taffy tính vị trí → vẽ lên lưới ô → Page (đã có)
                                                              └→ bản đồ vị trí → script (M4)
```

Thư mục mới `crates/metis-engine/src/flow/`:

| File | Nhiệm vụ |
|---|---|
| `mod.rs` | `render(prepared, viewport, reader) -> Result<Page>`; nối các bước |
| `boxes.rs` | DOM + `css::Style` → `Vec<BoxNode>` |
| `style.rs` | `css::Style` → `taffy::Style`, đơn vị là **ô** |
| `tree.rs` | Cài các trait của taffy cho cây khung |
| `inline.rs` | Chia chữ thành dòng, kể cả cạnh float |
| `table.rs` | Bảng → lưới |
| `canvas.rs` | Lưới ô, vẽ đè, cắt, xuất `lines` và `runs` |
| `paint.rs` | Vẽ cây khung lên lưới; điền `links/forms/controls/images/videos/borders/backgrounds/headings/main` |
| `layers.rs` | Fixed, dialog, popover, dock |
| `adapt.rs` | **Nơi duy nhất** chứa luật riêng cho terminal |

```rust
pub struct BoxNode {
    pub dom: Option<ego_tree::NodeId>,
    pub kind: Kind,
    pub css: crate::css::Style,
    pub style: taffy::Style,
    pub children: Vec<usize>,
    pub cache: taffy::Cache,
    pub unrounded: taffy::Layout,
    pub layout: taffy::Layout,
    pub hoisted: Vec<taffy::NodeId>,
    pub lines: Vec<LineBox>,              // chỉ Kind::Inline
}
pub enum Kind { Block, Flex, Grid, Inline(Vec<Item>), Picture(PictureBox), Control(ControlBox), Rule }
pub enum Item { Text { text: String, style: u16 }, Break, Marker(usize), Atom(usize), Float(usize) }
```

**Quy ước cố định:**
- 1 đơn vị taffy = 1 ô; ngang 10 px = 1 ô, dọc 16 px = 1 dòng, đúng như `css/lengths.rs`. Một dòng chữ cao 1.0. Cuối cùng gọi `round_layout`.
- **Khung ẩn danh:** khối có cả con khối lẫn con inline thì gom mỗi đoạn inline liền nhau vào một `Kind::Inline`.
- **Inline chứa khối** (`<a><div>…`): coi chính phần tử đó là khối.
- **Số link `[n]`:** khi gặp `<a>` hay nút, cất `Marker` vào hàng chờ; chữ, ảnh hoặc control đầu tiên bên trong nhận nó. Nhờ vậy số không bao giờ đứng một mình, và bỏ được `join_stranded_markers`.
- **`adapt.rs` tối đa 10 luật**, mỗi luật một hàm có tên, lý do và test. Luật mới cần bằng chứng trên ít nhất 3 trang. Bộ ban đầu:
  1. Chiều cao px là chiều cao tối thiểu, tối đa 8 dòng; `100vh` bỏ qua.
  2. Từ dài tối đa 18 ô không bị cắt (`WORD_FLOOR`).
  3. Hàng flex làm cột chữ hẹp hơn 30 ô thì cho xuống hàng.
  4. Icon không tên vẽ `▪`.
  5. Tối đa một dòng trống liên tiếp.

**Taffy:** dùng `0.17.0` (cần Rust 1.85, repo đang ghim 1.100), khai báo `default-features = false, features = ["std","flexbox","grid","block_layout","float_layout","calc","content_size"]`. Mẫu để làm theo là `examples/custom_tree_vec.rs` trong repo taffy: cây `Vec<Node>` riêng, `compute_cached_layout`, `compute_oof_layout`, `round_layout`. API đổi nhiều giữa các bản, nên **đọc docs.rs đúng bản 0.17.0, không viết theo trí nhớ**.

**Tái sử dụng, không viết lại:**
- Cascade: `css/cascade.rs`, `engine/scopes.rs` (`Sheets::style_allowed`, `generated`), `css/heuristics.rs`.
- Chữ và nhãn: `safe_text`, `break_pieces`, `has_break_point`, `action_label_for`, `href_label`, `select_text`, `image_label` (`engine.rs`); `ListStyle::marker`, `Transform::apply` (`css.rs`).
- Link trùng: `engine/links.rs`. Form: `forms.rs`, `paint_control` (`engine/text.rs`). Kích thước ảnh: `picture_box`, `picture_source` (`engine/fragment.rs`).
- Kết quả: giữ nguyên kiểu `Page` (`engine/page.rs`) để TUI không phải đổi.

---

## 4. Thứ tự và phân công

```
M0 đo lường ──┬─ M1 tốc độ, báo lỗi ───────────────┐
              ├─ M2 lõi bố cục → M3 đủ tính năng ──┼─ M4 vị trí cho script → M5 chạy web app → M8 nghiệm thu
              └─ M7 terminal ──────────────────────┘        M6 ảnh/video (sau M3)
```

| Luồng | File được sửa | Song song với |
|---|---|---|
| A – Bố cục (M2, M3) | `crates/metis-engine/src/flow/`, `css/`, `engine/` | B, C |
| B – Mạng, tốc độ (M1) | `src/network/`, `src/worker.rs`, `src/browser/loader.rs`, `updates.rs` | A, C |
| C – Terminal (M7) | `src/browser/draw.rs`, `paint.rs`, `src/graphics.rs`, `src/terminal.rs` | A, B |

Tối đa 2 luồng viết code cùng lúc, mỗi luồng một git worktree. Không để hai AI sửa cùng thư mục, vì đã từng xảy ra và gây lẫn commit.

**Trước khi bắt đầu:** đợi CI của `ae9e3ec`, xin phép người dùng mở PR `fix/runtime-and-web-quality` → `main`. Sau khi merge, mỗi giai đoạn một nhánh `v02/m0-measure`, `v02/m1-speed`…

---

## 5. Chi tiết từng giai đoạn

### M0 – Đo được thì mới sửa được

**[x] 0.1 Dọn kế hoạch và công cụ dev**
- Chép file này thành `docs/PLAN-v0.2.md`, thêm ô `[ ]` cho mỗi task. Ghi "Đã thay bằng PLAN-v0.2.md" ở đầu `PLAN-runtime-quality.md`, `PLAN-web-compat.md`, `EXPERIENCE_UPGRADE.md`. Thêm một dòng trỏ tới kế hoạch trong `AGENTS.md`.
- `scripts/dev.sh build|corpus|shot`: `build` tạo `target/fast/metis` và `dump_dom` bằng `cargo build --locked --profile fast`. Khai báo `[profile.fast]` trong `Cargo.toml`: `inherits="release"`, `lto=false`, `codegen-units=16`, `incremental=true`.
- `scripts/shot.py OUT.png URL GIÂY [PHÍM]`: chụp TUI thành ảnh, dựa trên `tests/startup.py::Session`.
- *Xong khi:* người mới clone chạy được cả ba lệnh theo hướng dẫn trong `CONTRIBUTING.md`.

**[x] 0.2 Chuẩn tham chiếu từ Chrome** (công cụ dev, không đi kèm bản phát hành)
- `tools/reference/capture.mjs`, dùng `playwright-core` và Chromium có sẵn trong `~/.cache/ms-playwright`. Thiếu `libasound.so.2` thì tải gói `.deb`, giải nén vào `~/.cache/metis-reference/lib` rồi đặt `LD_LIBRARY_PATH`; không cần sudo.
- Với mỗi trang: khung nhìn 1200×800, JS bật, ẩn danh, giữ sandbox của Chrome, tối đa 20 giây. Lưu vào `~/.cache/metis-render-corpus/<site>/`:
  - `chrome.dom.html`: DOM cuối cùng, đã bỏ `<script>`; nội dung stylesheet vào `chrome_cache/` theo định dạng mà `src/replay.rs` đọc.
  - `chrome.json`: các đoạn chữ **nhìn thấy** `{text,x,y,w,h}`, ảnh `{x,y,w,h}`, link `{text,href,x,y}`, chiều cao trang.
- *Bẫy:* bỏ chữ có `checkVisibility()` sai, rộng/cao dưới 2 px hoặc nằm ngoài khung. Không đưa dữ liệu trang vào repo.
- *Xong khi:* có dữ liệu cho 41 trang cũ cộng các trang mục 7 vào được; mở lại `chrome.json` đối chiếu bằng mắt 3 trang.

**[x] 0.3 Điểm bố cục `tests/layout_score.py run|show SITE|update`**
- Render `chrome.dom.html` bằng `dump_dom` ở chế độ `snapshot` (xem `tools/reference/README.md`), nên **điểm này không phụ thuộc JS**; bỏ qua trang `blocked`. So với `chrome.json`:

| Chỉ số | Cách tính | Mục tiêu |
|---|---|---|
| `recall` | % từ Chrome hiện mà Metis cũng hiện | ≥ 95 |
| `precision` | % từ Metis hiện mà Chrome cũng hiện (bỏ `[n]`) | ≥ 90 |
| `order` | chuỗi con chung dài nhất của các đoạn chữ / tổng số đoạn | ≥ 95 |
| `relation` | với các cặp đoạn cạnh nhau trong Chrome: tỉ lệ giữ đúng "cùng hàng, bên phải" hoặc "bên dưới" | ≥ 85 |
| `length` | số dòng Metis / (chiều cao Chrome / 16) | 0,4–1,3 |

- Điểm trang = 0,3·recall + 0,1·precision + 0,2·order + 0,4·relation. Baseline ghi vào `tests/layout_score_baseline.json`. `show` in hai cột cạnh nhau và liệt kê cặp sai.
- Ngưỡng mục tiêu là dự kiến; reviewer chốt lại sau khi có số đầu tiên.
- *Test:* HTML giả với `chrome.json` viết tay: đúng hoàn toàn = 100; đảo hai cột thì `relation` giảm; mất một đoạn thì `recall` giảm.

**[x] 0.4 Nhìn thấy lỗi của trang**
- `runtime/dom.js:2245`: `console.log/info/warn/error/debug` ghi vào bộ đệm tối đa 200 dòng × 500 ký tự, chỉ chuyển chuỗi, số và `error.stack`; không gọi getter của trang quá 1 lần mỗi tham số. Thêm `Page.console: Vec<String>` (`#[serde(default)]`) và kiểm tra trong `Page::validate`.
- F8 (`src/browser/draw.rs::draw_diagnostics`) hiện thêm mục "Console".
- `metis --dump --trace URL` in ra stderr: mốc thời gian (HTML, discover, CSS, script tải, script chạy, layout, số tick), từng tài nguyên (thời gian, byte, lỗi) và console. `--dump` chờ tối đa 5 giây cho trang có timer.
- *Test:* trang gọi `console.error` 10.000 lần không vượt giới hạn; `toString` ném lỗi không làm hỏng trang.

**[x] 0.5 Bộ trang thật `tests/sites.toml` + `tests/live_sites.py`**
- Mỗi trang ở mục 7: URL, chữ phải có, số link tối thiểu, thời gian tối đa, trạng thái mong đợi (`ok`, `login`, `blocked`). Chạy 3 trang song song, in bảng, không nằm trong CI chặn merge.

**[x] 0.6 Test chập chờn `tests/videos.py`** ("old pictures pile up in the terminal", đã trượt một lần trên Arch)
- Chạy 20 lần khi máy tải nặng để tái hiện, rồi sửa nguyên nhân. Không tăng thời gian chờ cho qua.

**Cổng M0:** có bảng điểm ban đầu của mọi trang trong `docs/IMPLEMENTATION.md`, và đã chạy `--trace` cho 5 trang trắng, ghi lỗi console của từng trang.

---

### M1 – Nhanh và nói rõ lý do

**[x] 1.1 Hiện chữ trước, chạy script sau** (lợi ích lớn nhất)
- `src/network/subresources.rs`: tách `download_all` thành hai lượt, CSS trước, script chạy nền trong cùng `thread::scope`.
- `src/network/render.rs`: khi CSS xong, render `javascript=false` trong một worker riêng. Nếu trang có ≥ 40 từ thì gọi `preview: &mut dyn FnMut(Page)`.
- `src/browser/loader.rs`: thêm `Response.provisional: bool`. `updates.rs`: phản hồi tạm chỉ gọi `Tab::set_page`, giữ trạng thái "Loading", **không** ghi history và không kết thúc lượt tải.
- Trên trang tạm: cuộn, tìm và mở link thường được; nút, form và link có script báo "Trang đang tải". Khi trang thật tới, giữ vị trí cuộn bằng `keep_place` (`src/browser/tab.rs`, hiện là hàm riêng của module đó).
- *Bẫy:* chế độ Standard chỉ cho một renderer sống; phải đóng worker xem trước rồi mới tạo worker chính, và `tests/memory.py` phải đạt. Bỏ xem trước khi có `Refresh`, tải xuống hoặc đăng nhập HTTP.
- *Test PTY:* máy chủ giả giữ script 3 giây, chữ phải hiện trước 1 giây; hủy giữa chừng; trang thật thay trang tạm mà không nhảy dòng; chỉ một mục history.

**[x] 1.2 Cắt thời gian theo số đo**
- Chạy `--trace` 3 lần cho uctalent, vnexpress, dantri, Hacker News, thegioididong, nytimes; lấy trung vị; lập bảng "bước nào tốn nhất".
- Sửa 3 bước tốn nhất, mỗi bước một commit có số trước/sau. Chỗ cần xem trước: HTML bị phân tích lại nhiều lần (discover, preview, run), tick lặp khi trang đã yên, `style_unfiltered` tính lại cho nút giống nhau.

**[x] 1.3 Thông báo lỗi đúng nguyên nhân**
- Hàm `diagnose(status, headers, page, console)` ở broker trả về một trong: bị chặn bot (403/503 kèm `cf-mitigated`, hoặc trang kiểm tra), mạng không tới được (DNS, hết giờ), cần đăng nhập, script lỗi (kèm lỗi đầu tiên), hết ngân sách (gợi ý phím `E`).
- Dùng chung cho TUI và `--dump`. *Test:* mỗi loại một fixture, và một trang 403 bình thường không bị gọi nhầm là chặn bot.

**[x] 1.4 Tự chuyển Expanded** khi trang trắng do vượt ngân sách: thử lại đúng một lần, có dòng báo. Tái dùng `outgrown` và `admin::raise`. Không tự thử lại POST.

**Cổng M1:** chữ đầu tiên trung vị ≤ 1,5 giây trên các trang tin trả HTML dưới 0,5 giây; không trang nào trắng mà thiếu lý do; bộ nhớ dưới giới hạn cũ.

---

### M2 – Lõi bố cục mới (sau công tắc `METIS_LAYOUT=new`)

**[ ] 2.1 Tách phần chuẩn bị.** Trong `engine/document.rs`, cắt `render_parsed_view` thành `prepare()` (title, CSP, stylesheet, resources) và phần dàn trang. Chỉ di chuyển code; mọi test và corpus phải giống hệt từng byte. Thêm `RenderRequest.new_layout: bool` (`serde default`), broker đặt từ `METIS_LAYOUT`; `dump_dom` đọc cùng biến.

**[ ] 2.2 `tree.rs`.** Thêm taffy, chép cấu trúc từ `custom_tree_vec.rs`, thêm `LayoutBlockContainer` và ghi đè `compute_block_child_layout` để `Kind::Inline` nhận `BlockContext`.
- Giới hạn: 50.000 khung, sâu 256; quá thì trả lỗi như hiện nay.
- *Test:* 10 cây dựng tay (khối lồng, flex co giãn, grid 3 cột, absolute), so tọa độ từng khung.

**[ ] 2.3 `style.rs`.** Bảng ánh xạ từng trường `css::Style` → `taffy::Style`. Phải bổ sung vào `css::Style`:
- `flex_column: bool` (hiện `flex-direction: column` đặt `flex=false`), `grid_template_rows`, `inset: [Option<Length>;4]`, `min_height`, `max_height`, `relative`, `sticky`, `clips`.
- *Bẫy:* bản cũ vẫn dùng các trường cũ, nên chỉ **thêm** trường, không đổi nghĩa.
- *Test:* bảng CSS → style mong đợi cho từng thuộc tính, kèm giá trị sai cú pháp.

**[ ] 2.4 `boxes.rs`.** Dựng cây theo quy ước mục 3: khung ẩn danh, blockify, hàng chờ Marker, `display:none/contents`, `::before/::after`, list marker, `<br>`, `<details>` đóng, iframe → "Open frame", `noscript`.
- *Test:* in cây dạng chữ (`Block > Inline "abc"`) và so với chuỗi mong đợi, khoảng 25 ca.

**[ ] 2.5 `inline.rs`.** Tách từ theo khoảng trắng và `break_pieces`; đo bằng `unicode-width` trên grapheme; `white-space` 5 kiểu; `text-align`; `vertical-align` bỏ qua; `inline-block` là `Atom`.
- min-content = từ dài nhất (theo luật 18 ô), max-content = tổng không xuống dòng.
- *Test:* tiếng Việt có dấu tổ hợp, CJK rộng 2 ô, emoji ghép, từ dài 500 ký tự, `nowrap`, khoảng trắng giữa hai thẻ inline (sửa luôn lỗi "Sign inSign up").

**[ ] 2.6 `canvas.rs` và `paint.rs`.** Lưới theo dòng, mỗi ô 8 byte (mã grapheme, mã style, cờ ô rộng); chỉ cấp phát tới cột phải nhất đã vẽ; tối đa 2 triệu ô. Thứ tự vẽ: nền → viền → con trong luồng → float → định vị theo `z-index`. Có vùng cắt cho `overflow`.
- *Bẫy:* vẽ đè nửa ký tự rộng phải thay cả hai ô bằng khoảng trắng.
- *Test:* đè, cắt, ký tự rộng ở mép, và `Page::validate` luôn đạt với 1.000 cây ngẫu nhiên (seed cố định).

**[ ] 2.7 Tương đương chức năng.** Link, nút, form, `focus`, headings, `main`, tải xuống, video, warnings. Chạy toàn bộ test cũ với bản mới: `METIS_LAYOUT=new cargo test -p metis-engine engine::`.
- Mỗi test đỏ xếp vào một nhóm: **lỗi thật** (sửa), hoặc **mô tả cách vá cũ** (ghi vào `docs/layout-test-review.md` kèm hành vi của Chrome, reviewer quyết).

**[ ] 2.8 Tốc độ.** Trang 5.000 nút dưới 60 ms ở bản release. Khi chỉ chữ đổi, giữ cache của khung không đổi. *Test:* `tests/reflow_benchmark.py` không chậm hơn bản cũ quá 20%.

**Cổng M2:** trang chỉ có khối, chữ, flex và grid đạt điểm ≥ bản cũ; TUI chạy được với `METIS_LAYOUT=new`.

---

### M3 – Đủ tính năng rồi thay bản cũ

- [ ] **3.1 Float.** Dùng `BlockContext::place_floated_box` và `find_content_slot` ngay trong `inline.rs`. Tham khảo ý tưởng ở `packages/blitz-dom/src/layout/inline/layout.rs` của Blitz; **không chép code**. Test: trái, phải, hai bên, `clear`, float cao hơn chữ, `overflow:hidden` cạnh float.
- [ ] **3.2 Định vị.** `absolute`, `relative`, `sticky` (coi như `relative`), `inset`, `z-index` qua `compute_oof_layout`. Menu đóng bằng `opacity:0`, `visibility:hidden` hoặc `clip` không được vẽ. Bỏ dần `pops_over`.
- [ ] **3.3 `layers.rs`.** Header `fixed` lên đầu trang, launcher góc dưới → `dock`, `<dialog>` và lớp phủ toàn trang → `popup`, popover đặt cạnh nút mở nó. Sửa để **Esc đóng được popover**.
- [ ] **3.4 `table.rs`.** Bảng → grid, có `colspan`, `rowspan`, `<caption>`, `thead`. Quá rộng thì co cột chữ dài trước, giữ cột số. Bảng dùng để dàn trang (như Hacker News) phải đúng.
- [ ] **3.5 Ảnh, player.** `Kind::Picture` dùng `picture_box`; tỉ lệ đưa vào `aspect_ratio` của taffy; khi biết kích thước thật thì chỉ dàn lại.
- [ ] **3.6 CSS còn thiếu.** Margin âm, `%` cho margin/padding, đường lưới có tên, `minmax`, `auto-fit/auto-fill`, `justify-items/self`, `align-content`, `@container` (coi như khung cha), `@supports`. Mỗi thuộc tính một commit nhỏ.
- [ ] **3.7 Reader, danh sách, `hr`, `progress`, `sup`** và phần còn lại của `engine/generated.rs`, `reader.rs`.
- [ ] **3.8 Vòng sửa theo điểm.** Lặp: `layout_score.py run` → lấy trang điểm thấp nhất → `show` → rút **một** nguyên nhân tổng quát → HTML tối thiểu → test → sửa → chạy lại mọi trang. Mỗi vòng một commit, ghi điểm trước/sau. Đây là chỗ chất lượng thật sự tăng, nên dành nhiều phiên nhất.
- [ ] **3.9 Đổi mặc định sang bản mới** khi: điểm trung bình cao hơn bản cũ ít nhất 10; không trang nào thấp hơn quá 3; mọi bài PTY, bộ nhớ và 4 bản Linux đạt; người dùng xem ảnh chụp 10 trang và đồng ý.
- [ ] **3.10 Xóa bản cũ.** `Layout::walk`, `flex.rs`, `grid.rs`, `fragment.rs`, `fixed.rs`, `sizing.rs`, `table.rs`, `incremental.rs` và phần thừa của `postprocess.rs`; bỏ công tắc. Chuyển các hàm còn dùng sang `flow/`. Thay `render_quality.py` bằng `layout_score.py` trong CI.

---

### M4 – Cho script biết vị trí thật

- [x] **4.1 Bản đồ vị trí.** Sau khi dàn trang, `src/worker.rs` đưa `node_id → [x,y,w,h]` (ô × 10 px, × 16 px) vào VM, theo cách `runtime/computed_style.rs` đưa dữ liệu vào `dom.js`. Chỉ là dữ liệu số, không thêm quyền gì cho script. Tối đa 50.000 mục.
- [x] **4.2 Dùng bản đồ** trong `measuredRect`, `dimensions`, `offsetParent`, `offsetTop/Left`, `scrollHeight`, `elementFromPoint` (`dom.js` khoảng dòng 920–975 và 1696).
- [ ] **4.3 Vòng dàn trang.** Chạy script → snapshot → dàn → cập nhật bản đồ → `ResizeObserver`/`IntersectionObserver` → nếu DOM đổi thì dàn lại, tối đa 2 lần mỗi lượt để không lặp vô hạn.
- [ ] **4.4 Cuộn.** (Đã xong `scrollY`, `scroll` và `IntersectionObserver`; còn `scrollTo`/`scrollIntoView`.) TUI gửi vị trí cuộn, gộp tối đa 10 lần/giây; cập nhật `scrollY`, bắn `scroll`, và `IntersectionObserver` chỉ báo phần tử gần màn hình (cộng 2 màn hình đệm). Nhờ vậy danh sách cuộn vô hạn tải thêm đúng lúc.
- *Bẫy:* trang từng dựa vào "luôn thấy" để tải ảnh lazy có thể mất ảnh; chạy lại `tests/pictures.py` và corpus JS.
- *Test:* carousel đo chiều rộng, menu canh theo nút, danh sách 1.000 mục chỉ tải thêm khi cuộn, observer tự đổi kích thước không lặp mãi.

**Cổng M4:** không trang nào trong corpus JS mất quá 3% từ; TodoMVC vẫn 8/8.

---

### M5 – Chạy được web app

**Quy trình bắt buộc cho mỗi trang trắng** (nguyên nhân từng trang hiện chưa biết, đừng đoán):
1. `metis --dump --trace URL`, ghi lỗi **đầu tiên** trong console, tài nguyên lỗi, giới hạn bị chạm.
2. Mở cùng URL bằng `capture.mjs` để biết Chrome có thấy nội dung khi chưa đăng nhập không. Nếu Chrome cũng không, đổi trạng thái mong đợi thành `login` hoặc `blocked`.
3. Viết trang tối thiểu gây đúng lỗi đó, thêm test vào `runtime/*_tests.rs`.
4. Cài API theo chuẩn web, có giới hạn; không trả hàm giả luôn báo thành công.
5. Chạy lại corpus JS, TodoMVC và `tests/live_sites.py`.

| Task | Trang | Việc đã biết trước |
|---|---|---|
| [ ] 5.1 | YouTube: trang chủ, tìm kiếm, xem | Kết quả tìm kiếm trắng trong `--dump`; từng chập chờn trong TUI |
| [ ] 5.2 | Discord login | Trắng, cần trace |
| [ ] 5.3 | Shopee | Trắng; từng thiếu `PerformanceObserver`, đã thêm |
| [ ] 5.4 | Lazada | Nội dung trả về không ổn định, xác định chặn bot trước |
| [ ] 5.5 | Facebook, X, ChatGPT | Hiện được trang chưa đăng nhập; ChatGPT từng có 3 lỗi script |
| [ ] 5.6 | API chung | Các selector `:valid/:invalid/:lang`, `fetch` stream thật, IndexedDB Blob/File, WebCrypto RSA/ECDSA; chỉ làm khi trace cho thấy trang cần |
| [ ] 5.7 | Iframe tương tác | **Viết thiết kế trước**: iframe khác origin chạy ở worker riêng, nói chuyện bằng `postMessage` qua broker. Cần reviewer duyệt vì đụng bảo mật và bộ nhớ |

**Cổng M5:** mỗi trang `ok` ở mục 7 đạt bài thử; trang `blocked` hiện đúng lý do.

---

### M6 – Ảnh và video

- [ ] **6.1 SVG viết thẳng trong trang.** Worker xuất cây `<svg>` thành chuỗi tối đa 64 KB, thay `currentColor`, đưa vào `Page.images` dạng `data:`; `media.rs::draw_svg` vẽ trong worker ảnh. SVG dưới 3 ô mà nằm cạnh chữ thì bỏ.
- [ ] **6.2 Ảnh nền CSS.** Vẽ `background-image: url()` khi khung không có chữ và lớn hơn 4×2 ô. Bỏ ảnh nền trang trí nằm sau chữ.
- [ ] **6.3 Canvas.** Gửi điểm ảnh của `runtime/canvas.js` như một ảnh; vẽ lại tối đa 5 lần/giây.
- [ ] **6.4 Trình phát trong trang.** Hiện chỉ xem trước 30 giây đầu, không tiếng. Mở rộng `src/video.rs`: giải mã nối tiếp từng đoạn để xem hết video, tua, thanh tiến độ; tiếng do `mpv --no-video` phát, và lấy đồng hồ của `mpv` để khớp hình. Không có thiết bị âm thanh (SSH) thì phát không tiếng và báo.
- [ ] **6.5 YouTube trong trang** qua `yt-dlp` + `mpv`; `metis doctor` báo khi `yt-dlp` cũ quá 90 ngày kèm lệnh cập nhật.
- *Test:* file hỏng, SVG tham chiếu file ngoài (phải bị chặn), video dài, thiếu từng công cụ.

---

### M7 – Tốt trên 4 loại terminal

| Môi trường | Việc cần làm |
|---|---|
| Windows Terminal | Sixel khi terminal báo hỗ trợ; nếu không thì ô `▚`; kiểm tra cuộn không để lại vệt ảnh |
| SSH | Đo byte mỗi lần cuộn; chỉ gửi ô thay đổi; ảnh gửi sau khi dừng cuộn; tự giảm hình/giây theo tốc độ thật |
| Console Linux | Viền ASCII, 16 màu, `▀`; mọi ký tự ngoài font console phải có thay thế |
| Kitty/Ghostty/WezTerm | Giao thức Kitty, xóa ảnh cũ theo id |

- [ ] **7.1** `tests/terminal_matrix.py`: chạy cùng một kịch bản với 4 cấu hình (`TERM`, trả lời dò tính năng, cỡ 80×24, 120×36, 200×50) bằng terminal giả; so số byte và ảnh chụp.
- [ ] **7.2** Dễ dùng: gợi ý số link theo phần gõ, danh sách link có tên, ô địa chỉ tìm kiếm, trợ giúp ngắn cho lần đầu. Không đổi luồng mở đầu `metis` → chọn profile → trang chủ.
- [ ] **7.3** Chữ phải sang trái, bộ gõ tiếng Việt/CJK, upload nhiều file.
- [ ] **7.4** `docs/TERMINAL-CHECKLIST.md`: 12 bước cho **người dùng thử trên terminal thật**. Terminal giả không thay được bước này.

---

### M8 – Nghiệm thu và phát hành

- [ ] **8.1** Chạy đủ bài thử mục 7. Đăng nhập do **người dùng tự làm** bằng tài khoản của mình; AI không xin và không ghi mật khẩu.
- [ ] **8.2** Cài thật gói `.deb` trên Ubuntu/Debian sạch; chạy bản nén trên Fedora/Arch.
- [ ] **8.3** `scripts/validate_release.py`, bộ nhớ, 4 bản Linux, `cargo audit`, `tests/security_browser.py`, `tests/fuzz_worker.py` có thêm cây khung ngẫu nhiên.
- [ ] **8.4** Cập nhật README, COMPATIBILITY, ghi chú phát hành. Người dùng bấm phát hành.

---

## 6. Điều kế hoạch này không hứa

- Google Search, Stack Overflow, Booking có thể tiếp tục chặn. Metis chỉ báo rõ và gợi ý nơi khác (ví dụ DuckDuckGo).
- Google/Facebook có thể từ chối đăng nhập từ trình duyệt lạ. CAPTCHA và khung thanh toán phụ thuộc task 5.7.
- Netflix và video có DRM không phát được.
- Terminal không có Kitty/Sixel chỉ hiện ảnh bằng ô màu, không thể nét như GUI.

---

## 7. Bài nghiệm thu trên trang thật

| Nhóm | Trang | Phải làm được |
|---|---|---|
| Tin, tài liệu | uctalent.io/jobs | Thấy logo cạnh đúng công ty; mở một việc; quay lại đúng chỗ |
| | vnexpress.net, dantri.com.vn, tuoitre.vn | Tin chính đọc được trong màn hình đầu hoặc sau phím `m`; mở bài; ảnh đúng chỗ |
| | Wikipedia, MDN | Hộp thông tin nằm bên phải; mục lục nhảy đúng; bảng đúng cột |
| Lập trình | GitHub | Danh sách file có đủ cột; mở file; tìm chữ; người dùng đăng nhập |
| | Hacker News | Mỗi tin 2 dòng như Chrome; mở bình luận |
| | reddit.com/r/rust | Bài viết ở cột chính, cột phụ bên phải; cuộn tải thêm |
| | docs.rs | Mã giữ thụt lề; menu bên trái |
| Xã hội, video | YouTube | Tìm → danh sách → mở video → phát |
| | Facebook, X, Discord | Trang đăng nhập dùng được; người dùng tự thử đăng nhập |
| | ChatGPT | Ô nhập gửi được, câu trả lời hiện dần |
| Mua sắm | tiki.vn, thegioididong.com | Lưới sản phẩm thẳng cột: ảnh, tên, giá; tìm; mở sản phẩm |
| | shopee.vn, lazada.vn | Như trên, hoặc báo đúng lý do bị chặn |
| Bị chặn | stackoverflow.com, google.com/search | Thông báo đúng nguyên nhân, không trắng |

---

## 8. Kiểm chứng toàn bộ

1. **Mỗi task:** các lệnh ở mục 2, kèm báo cáo theo mẫu.
2. **Mỗi giai đoạn:** reviewer đọc diff, tự chạy lại kiểm tra chứ không tin báo cáo, xem ảnh chụp 10 trang, tìm code vá theo trang (`grep` tên miền trong `src` và `crates`), rồi chạy `python3 scripts/test_distros.py` cho 4 bản Linux.
3. **Cuối cùng:** `python3 tests/live_sites.py`, `python3 tests/layout_score.py run`, `python3 tests/memory.py`, `tests/security_browser.py`, và checklist terminal thật do người dùng làm.

## 9. Mẫu giao việc cho Sonnet

> Đọc `AGENTS.md` và `docs/PLAN-v0.2.md` mục 2, 3 và task **X.Y**. Chỉ làm task X.Y trên nhánh `v02/…`. Trước khi sửa, viết ra: file sẽ đụng, test sẽ thêm, điều chưa rõ. Nếu mô tả không khớp code, dừng và báo. Làm theo thứ tự: test đỏ → sửa → test xanh → kiểm tra bắt buộc ở mục 2 → commit cục bộ. Không push. Kết thúc bằng báo cáo theo mẫu, gồm cả phần chưa làm.

Mỗi phiên một task. Task 2.x, 3.8 và 5.x nên có phiên mới cho mỗi lần làm để ngữ cảnh gọn.
