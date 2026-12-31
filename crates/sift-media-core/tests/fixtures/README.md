# Mode fixture corpus

Static media fixtures for sealed plan and mode tests.

- `media/exif_date_camera.jpg`: EXIF DateTimeOriginal and camera Make/Model.
- `media/exif_gps_bangalore.jpg`: EXIF GPS near Bengaluru, India.
- `media/exif_gps_zero.jpg`: EXIF GPS `(0, 0)`; must be treated as no location.
- `media/plain.png`: valid PNG header with no camera metadata.
- `media/Screenshot_2024-05-06.png`: readable PNG with a screenshot-style name.
- `media/broken.png`: truncated PNG; unreadable for the Type readable check.
- `media/video_camera_gps.mp4`: mvhd creation time plus `©mak`, `©mod`, `©xyz`.
- `media/video_out_of_range.mp4`: camera plus invalid GPS latitude.

Tests set fixed library IDs and file modification times. Golden digests live in
`tests/golden/modes/`. The timestamp is part of the sealed plan digest.
