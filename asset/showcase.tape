Output asset/showcase.gif

Set Shell "bash"
Set FontFamily "JetBrains Mono"
Set FontSize 18
Set Width 1200
Set Height 760
Set Padding 24
Set Theme "Catppuccin Mocha"
Set TypingSpeed 35ms

Hide
Type "clear"
Enter
Type "rm -rf /tmp/sift-showcase"
Enter
Type "mkdir -p /tmp/sift-showcase/input/trip"
Enter
Type "printf 'same-photo-bytes' > /tmp/sift-showcase/input/IMG_20240505_140000.jpg"
Enter
Type "printf 'same-photo-bytes' > /tmp/sift-showcase/input/trip/IMG_20240505_140000-copy.jpg"
Enter
Type "printf 'other-photo-bytes' > /tmp/sift-showcase/input/IMG_20240606_090000.jpg"
Enter
Type "export SIFT_OUT=/tmp/sift-showcase/out"
Enter
Type "export SIFT_DATA_DIR=/tmp/sift-showcase/data"
Enter
Type "export SIFT_CACHE_DIR=/tmp/sift-showcase/cache"
Enter
Type "clear"
Enter
Sleep 5s
Show

Type "./target/release/sift doctor"
Enter
Sleep 2s

Type "./target/release/sift scan /tmp/sift-showcase/input"
Enter
Sleep 2s

Type "./target/release/sift dedup plan --kinds exact"
Enter
Sleep 2s

Type "./target/release/sift review list"
Enter
Sleep 3s

Type "./target/release/sift dates --granularity week"
Enter
Sleep 2s

Type "./target/release/sift dates --granularity week --apply"
Enter
Sleep 3s

Type "find /tmp/sift-showcase/out -type f"
Enter
Sleep 3s

Type "./target/release/sift undo"
Enter
Sleep 3s

Type "find /tmp/sift-showcase/input -type f"
Enter
Sleep 2s
