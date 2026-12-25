#!/bin/sh
# Checks the Rust code for Windows from Linux. The crates with C code and the icon of the app get stand-in compilers that
# only create the output file, because nothing is linked.
set -eu
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
cat > "$folder/stub" <<'STUB'
#!/bin/sh
previous=
for argument in "$@"; do
  case "$argument" in
    '/?') echo 'OVERVIEW: LLVM Resource Converter, stand-in. /no-preprocess' ;;
    -Fo*) : > "${argument#-Fo}" ;;
    /Fo*) : > "${argument#/Fo}" ;;
    -out:*) : > "${argument#-out:}" ;;
    /OUT:*) : > "${argument#/OUT:}" ;;
  esac
  if [ "$previous" = /fo ]; then : > "$argument"; fi
  previous=$argument
done
STUB
chmod +x "$folder/stub"
for name in cl.exe lib.exe rc.exe; do cp "$folder/stub" "$folder/$name"; done
export CC_x86_64_pc_windows_msvc="$folder/cl.exe"
export CXX_x86_64_pc_windows_msvc="$folder/cl.exe"
export AR_x86_64_pc_windows_msvc="$folder/lib.exe"
export RC_x86_64_pc_windows_msvc="$folder/rc.exe"
export PATH="$folder:$PATH"
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
