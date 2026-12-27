Output asset/showcase.gif

Set Shell "bash"
Set FontFamily "JetBrainsMono Nerd Font Mono"
Set FontSize 18
Set Width 1200
Set Height 760
Set Padding 24
Set Theme "Catppuccin Frappe"
Set TypingSpeed 0ms

Hide
Type "clear"
Enter
Type "export LARPAPERS_OUT=/home/paul/Pictures/larpapers/color-coded LARPAPERS_DATA=/home/paul/.local/share/sift-larpapers LARPAPERS_CACHE=/home/paul/.cache/sift-larpapers TAX=/home/paul/Pictures/larpapers/colors.toml MODEL=RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX"
Enter
Type "export PHOTOS_OUT=/home/paul/Pictures/sorted-backup-by-sift PHOTOS_DATA=/home/paul/.local/share/sift-google-photos PHOTOS_CACHE=/home/paul/.cache/sift-google-photos"
Enter
Type "sift_larpapers() { ./target/release/sift --out $LARPAPERS_OUT --data-dir $LARPAPERS_DATA --cache-dir $LARPAPERS_CACHE $@; }"
Enter
Type "sift_photos() { ./target/release/sift --out $PHOTOS_OUT --data-dir $PHOTOS_DATA --cache-dir $PHOTOS_CACHE $@; }"
Enter
Type "clear"
Enter
Set TypingSpeed 35ms
Sleep 2s
Show

Type "echo == semantic color copies =="
Enter
Sleep 1s

Type "sift_larpapers classify --taxonomy $TAX --model $MODEL"
Enter
Sleep 4s

Type "sift_larpapers organize --taxonomy $TAX --model $MODEL --apply"
Enter
Sleep 5s

Type "tree -d --noreport -L 2 $LARPAPERS_OUT/Tags"
Enter
Sleep 2s

Type "find $LARPAPERS_OUT/Tags -type f | wc -l"
Enter
Sleep 2s

Type "echo == google photos week sort =="
Enter
Sleep 1s

Type "sift_photos dates --granularity week"
Enter
Sleep 2s

Type "clear"
Enter
Type "sift_photos dates --granularity week --apply"
Enter
Wait+Screen@12m /moved/
Sleep 2s

Type "tree -d --noreport -L 2 $PHOTOS_OUT/Dates | head -16"
Enter
Sleep 2s

Type "find $PHOTOS_OUT/Dates -type f | wc -l"
Enter
Sleep 2s
