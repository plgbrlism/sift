Output asset/showcase.gif

Set Shell "bash"
Set FontFamily "JetBrainsMono Nerd Font Mono"
Set FontSize 18
Set Width 1200
Set Height 760
Set Padding 32
Set LineHeight 1.25
Set Theme "Catppuccin Frappe"
Set TypingSpeed 0ms

Hide
Type "clear"
Enter
Type "export SHOW=/home/paul/Pictures/showcase-sift TAX=/home/paul/Pictures/showcase-sift/colors.toml MODEL=RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX"
Enter
Type "rm -rf $SHOW/work $SHOW/out $SHOW/state"
Enter
Type "mkdir -p $SHOW/work $SHOW/out/color-coded $SHOW/out/sorted $SHOW/state"
Enter
Type "cp -a $SHOW/source/. $SHOW/work/"
Enter
Type "cp -a $SHOW/.state-master/. $SHOW/state/"
Enter
Type "colors() { ./target/release/sift --out $SHOW/out/color-coded --data-dir $SHOW/state/colors --cache-dir $SHOW/cache $@; }"
Enter
Type "photos() { ./target/release/sift --out $SHOW/out/sorted --data-dir $SHOW/state/photos --cache-dir $SHOW/cache $@; }"
Enter
Type "clear"
Enter
Set TypingSpeed 35ms
Sleep 1s
Show

Type "echo == semantic color copies =="
Enter
Sleep 1s
Enter

Type "colors doctor"
Enter
Sleep 2s
Enter

Type "colors scan $SHOW/work/colors"
Enter
Sleep 2s
Enter

Type "colors classify --taxonomy $TAX --model $MODEL"
Enter
Sleep 5s
Enter

Type "colors organize --taxonomy $TAX --model $MODEL"
Enter
Sleep 2s
Enter

Type "colors organize --taxonomy $TAX --model $MODEL --apply"
Enter
Sleep 4s
Enter

Type "tree -d --noreport -L 2 $SHOW/out/color-coded/Tags"
Enter
Sleep 3s
Enter

Type "find $SHOW/out/color-coded/Tags -type f | wc -l"
Enter
Sleep 2s

Type "clear"
Enter
Type "echo == google photos week sort =="
Enter
Sleep 1s
Enter

Type "photos scan $SHOW/work/photos"
Enter
Sleep 2s
Enter

Type "photos dates --granularity week"
Enter
Sleep 2s
Enter

Type "photos dates --granularity week --apply"
Enter
Sleep 4s
Enter

Type "tree -d --noreport -L 2 $SHOW/out/sorted/Dates | head -16"
Enter
Sleep 3s
Enter

Type "find $SHOW/out/sorted/Dates -type f | wc -l"
Enter
Sleep 2s

Type "clear"
Enter
Type "echo == undo =="
Enter
Sleep 1s
Enter

Type "colors undo --dry-run"
Enter
Sleep 2s
Enter

Type "colors undo"
Enter
Sleep 3s
Enter

Type "photos undo --dry-run"
Enter
Sleep 2s
Enter

Type "photos undo"
Enter
Sleep 3s
Enter

Type "find $SHOW/out -type f | wc -l"
Enter
Sleep 2s
Enter

Type "find $SHOW/work -type f | wc -l"
Enter
Sleep 2s
