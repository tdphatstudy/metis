# Test cũ còn đỏ với bố cục mới (task 2.7)

Chạy bằng `METIS_LAYOUT=new cargo test -p metis-engine --locked engine::`. Ngày đo 25/12/2026:
161 đạt, 12 đỏ. Cả 12 đều mô tả cách làm của bản cũ, không phải lỗi của bản mới. Chưa test nào
bị sửa hay bỏ qua: bản cũ vẫn là mặc định và vẫn phải đạt. Người duyệt quyết từng dòng trước
khi đổi mặc định (task 3.9).

"Chrome" dưới đây là hành vi theo đặc tả CSS, chưa đo từng trường hợp bằng trình duyệt.

| Test (`engine::`) | Bản cũ mong | Bản mới làm | Chrome |
|---|---|---|---|
| `incremental::…batch_edits_reuse_unaffected_blocks…` | Dùng lại khối đã dàn | Dàn lại từ đầu | Không liên quan; xét lại theo số đo tốc độ (2.8) |
| `incremental::…block_cache_does_not_override_media_rules…` | Như trên | Như trên | Như trên |
| `incremental::…wraps_styles_and_links_match_fresh_pages…` | Như trên | Như trên | Như trên |
| `a_min_content_grid_track…` (nửa sau) | `1fr min-content` không ghi rộng: chia đôi | Cột `min-content` rộng vừa nội dung | Cột hẹp bằng từ dài nhất |
| `a_navigation_row_that_fits_the_line…` | Nhãn thanh điều hướng không xuống dòng | Các mục co theo tỉ lệ, nhãn dài xuống dòng | Co theo tỉ lệ |
| `a_picture_column_gives_its_unused_width…` | Cột ảnh chưa rõ cỡ nhường chỗ cho chữ | Giữ độ rộng trang đặt | Giữ độ rộng |
| `border_boxes_reserve_cells…` (margin 120ch) | Chừa đúng một ô nội dung | Lề hai bên tối đa 1/3 khung | Cuộn ngang |
| `flex_rows_wrap_when_minimum_sizes_do_not_fit` | Hàng `nowrap` tự xuống dòng | Co các mục trên một hàng | Co trên một hàng |
| `grid_items_spanning_rows…` | Phần cao dư dồn vào hàng cuối | Chia đều cho các hàng | Chia đều |
| `pinned_bars_follow_active_external_styles…` | Nút ghim góc phải nằm sát trái | Sát phải | Sát phải |
| `white_space_pre_wrap_keeps_spaces…` | Giữ dấu cách cuối dòng bị ngắt | Bỏ (không nhìn thấy) | Dấu cách treo, không nhìn thấy |
| `visibility_preserves_cells…` | Giữ từng dòng trống của `<pre>` ẩn | Gộp còn một dòng trống | Giữ chỗ |

Hai dòng cuối là khác biệt bản mới **kém** trung thành hơn Chrome, mức ảnh hưởng nhỏ.
