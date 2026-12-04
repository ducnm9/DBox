#!/usr/bin/env bash
# Build Wine từ mã nguồn CrossOver chính thức (CodeWeavers công bố theo LGPL) để chạy DXMT
# (Direct3D 10/11 sang Metal). Wine Staging thuần không xuất các hàm winemac.drv mà DXMT cần
# ("Wine has no exported symbols needed by DXMT"); bản CrossOver thì có.
#
# Không cần Homebrew bản Intel (cần sudo): thư viện x86_64 (freetype, gnutls, SDL2, vulkan...)
# lấy từ bản Wine Staging đã cài (runtime/wine-staging), header lấy từ Homebrew ARM (header không
# phụ thuộc kiến trúc). Build x86_64 qua Rosetta, WoW64 (một bản Wine chạy cả app 32 và 64-bit).
# Công thức tham khảo: github.com/srimanachanta/winecx-dist, github.com/sowoky/osxEQL.
#
# Dùng: scripts/build-wine-cx.sh [phiên bản]      (mặc định 26.2.0)
# Kết quả: runtime/wine-cx-<phiên bản>/bin/wine     Log: log/build-wine-cx.log
# Cần: brew install mingw-w64 bison freetype gnutls sdl2 vulkan-headers
. "$(dirname "$0")/config.sh"
set +e

CX="${1:-26.2.0}"
WORK="$DL_DIR/cx"
TARBALL="$WORK/crossover-sources-$CX.tar.gz"
SRCROOT="$WORK/cx-$CX"
SRC="$SRCROOT/sources/wine"
BUILD="$WORK/build-$CX"
DEPS="$WORK/deps-$CX"
DEST="$RUNTIME_DIR/wine-cx-$CX"
STAGING_LIB="$RUNTIME_DIR/wine-staging/Wine Staging.app/Contents/Resources/wine/lib"
LOGF="$LOG_DIR/build-wine-cx.log"
BREW=/opt/homebrew
step() { log "$*"; echo "=== $(date '+%H:%M:%S') $*" >>"$LOGF"; }
fail() { warn "$*"; echo "THẤT BẠI: $*" >>"$LOGF"; exit 1; }

mkdir -p "$WORK" "$LOG_DIR"
: >"$LOGF"
[[ -d "$STAGING_LIB" ]] || fail "Không thấy $STAGING_LIB (cần Wine Staging để lấy thư viện x86_64)"
for t in x86_64-w64-mingw32-gcc i686-w64-mingw32-gcc; do command -v $t >/dev/null || fail "Thiếu $t: brew install mingw-w64"; done
[[ -x "$BREW/opt/bison/bin/bison" ]] || fail "Thiếu bison: brew install bison"

step "1/6 Tải mã nguồn CrossOver $CX"
if [[ ! -s "$TARBALL" ]]; then
  curl -fL --retry 3 -o "$TARBALL.part" "https://media.codeweavers.com/pub/crossover/source/crossover-sources-$CX.tar.gz" >>"$LOGF" 2>&1 \
    && mv "$TARBALL.part" "$TARBALL" || fail "Tải mã nguồn lỗi"
fi

step "2/6 Giải nén sources/wine"
if [[ ! -x "$SRC/configure" ]]; then
  rm -rf "$SRCROOT"; mkdir -p "$SRCROOT"
  tar xzf "$TARBALL" -C "$SRCROOT" sources/wine >>"$LOGF" 2>&1 || fail "Giải nén lỗi"
fi
[[ -x "$SRC/configure" ]] || fail "Không có $SRC/configure"

step "3/6 Chuẩn bị thư viện x86_64 và header"
if [[ ! -f "$BUILD/Makefile" || "${RECONFIGURE:-}" == 1 ]]; then
rm -rf "$DEPS"; mkdir -p "$DEPS/lib" "$DEPS/include"
cp -a "$STAGING_LIB"/*.dylib "$DEPS/lib/"
# Đặt tên cài đặt "@rpath/<tên file có phiên bản>" cho mọi thư viện (rồi ký lại, vì đổi tên làm mất
# chữ ký). configure rút tên thư viện Wine sẽ dlopen lúc chạy bằng `otool -L | sed "s/^.*\/\(lib...\)/"`
# (aclocal.m4, WINE_CHECK_SONAME): cần có "/" trước tên. Bản Gcenx đặt tên trần ("libfreetype.dylib")
# nên configure ghi cả dòng "libfreetype.dylib (compatibility version ...)" và Wine không nạp được
# freetype/gnutls khi chạy. Với "@rpath/..." configure ghi "libfreetype.6.dylib" như bản Gcenx.
for f in "$DEPS/lib"/*.dylib; do
  [[ -L "$f" ]] && continue
  install_name_tool -id "@rpath/$(basename "$f")" "$f" >>"$LOGF" 2>&1
  codesign -f -s - "$f" >>"$LOGF" 2>&1
done
# Chỉ đưa vào đúng header cần (header khác trong Homebrew ARM có thể phụ thuộc kiến trúc).
for h in freetype2 gnutls SDL2 vulkan vk_video; do ln -s "$BREW/include/$h" "$DEPS/include/$h"; done
fi

export PATH="$BREW/opt/bison/bin:$BREW/bin:/usr/bin:/bin:/usr/sbin:/sbin"
# Ghi rõ -arch x86_64: /usr/bin/clang là lớp vỏ của Xcode, gọi clang thật mà không giữ
# kiến trúc của `arch -x86_64`, nên nếu không ghi sẽ biên dịch ra arm64.
export CC="clang -arch x86_64" CXX="clang++ -arch x86_64"
export i386_CC=i686-w64-mingw32-gcc x86_64_CC=x86_64-w64-mingw32-gcc
export MACOSX_DEPLOYMENT_TARGET=10.15
export CPPFLAGS="-I$DEPS/include"
export CFLAGS="-O2 -Wno-deprecated-declarations -Wno-format -Wno-incompatible-function-pointer-types -Wno-int-conversion"
export CROSSCFLAGS="-O2 -Wno-incompatible-pointer-types"
export LDFLAGS="-L$DEPS/lib -Wl,-headerpad_max_install_names -Wl,-rpath,@loader_path/../../ -Wl,-rpath,@loader_path/"
export FREETYPE_CFLAGS="-I$DEPS/include/freetype2" FREETYPE_LIBS="-L$DEPS/lib -lfreetype"
export GNUTLS_CFLAGS="-I$DEPS/include" GNUTLS_LIBS="-L$DEPS/lib -lgnutls"
export SDL2_CFLAGS="-I$DEPS/include/SDL2 -D_THREAD_SAFE" SDL2_LIBS="-L$DEPS/lib -lSDL2"
export PKG_CONFIG_LIBDIR=/nonexistent   # không để pkg-config trả về thư viện ARM của Homebrew

# Không truyền --with-opengl: cờ đó bắt buộc có EGL (OpenGL kiểu Linux). Trên macOS winemac.drv
# dùng OpenGL qua CGL của Apple, được build mặc định (D3D9 của Wine vẽ bằng đường này).
step "4/6 configure (x86_64 qua Rosetta, WoW64)"
# Đã configure rồi thì dùng lại (make chạy tiếp từ chỗ dừng). Cấu hình lại: RECONFIGURE=1.
if [[ -f "$BUILD/Makefile" && "${RECONFIGURE:-}" != 1 ]]; then
  log "Dùng lại thư mục build đã configure ($BUILD)"; cd "$BUILD" || fail "cd build"
else
rm -rf "$BUILD"; mkdir -p "$BUILD"; cd "$BUILD" || fail "cd build"
arch -x86_64 "$SRC/configure" \
  --prefix= --disable-tests --enable-archs=i386,x86_64 \
  --with-coreaudio --with-cups --with-freetype --with-gnutls --with-mingw --with-opencl \
  --with-pthread --with-sdl --with-unwind --with-vulkan \
  --without-alsa --without-capi --without-dbus --without-fontconfig --without-gettext --without-gettextpo \
  --without-gphoto --without-gssapi --without-gstreamer --without-inotify --without-krb5 --without-netapi \
  --without-oss --without-pcap --without-pulse --without-sane --without-udev --without-usb --without-v4l2 \
  --without-wayland --without-x >>"$LOGF" 2>&1 || fail "configure lỗi (xem $LOGF)"
grep -E "^configure: (WARNING|error)|could not find|won't be supported" "$LOGF" | tail -20 >>"$LOGF.tomtat"
fi

# Công cụ phụ dựng trong lúc build (vd tools/sfnt2fon tạo font) liên kết libfreetype.dylib bằng
# tên trần. Không dùng được DYLD_*_LIBRARY_PATH (macOS xoá các biến này khi chạy arch/make, là
# chương trình hệ thống được SIP bảo vệ). dyld có tìm trong thư mục hiện tại (thư mục build),
# nên đặt symlink tới thư viện ở đó.
for f in "$DEPS/lib"/*.dylib; do ln -sf "$f" "$BUILD/$(basename "$f")"; done
step "5/6 make (khoảng 30-60 phút)"
arch -x86_64 make -j"$(sysctl -n hw.ncpu)" >>"$LOGF" 2>&1 || fail "make lỗi (xem $LOGF)"

step "6/6 Cài vào $DEST"
rm -rf "$DEST.new"; mkdir -p "$DEST.new"
arch -x86_64 make install-lib DESTDIR="$DEST.new" >>"$LOGF" 2>&1 || fail "make install-lib lỗi"
cp -a "$DEPS/lib/"*.dylib "$DEST.new/lib/"   # thư viện x86_64 đi kèm (rpath @loader_path/../../)
# Wine Gecko (trình duyệt nhúng) và Wine Mono (.NET): thiếu thì mỗi lần tạo ổ C: ảo Wine hiện hộp
# thoại mời tải về. Phải đúng phiên bản bản Wine này yêu cầu (dlls/appwiz.cpl/addons.c).
GV=$(sed -n 's/^#define GECKO_VERSION "\(.*\)"/\1/p' "$SRC/dlls/appwiz.cpl/addons.c")
MV=$(sed -n 's/^#define MONO_VERSION "\(.*\)"/\1/p' "$SRC/dlls/appwiz.cpl/addons.c")
SHARE_STAGING="$(dirname "$STAGING_LIB")/share/wine"
mkdir -p "$DEST.new/share/wine/gecko" "$DEST.new/share/wine/mono"
for a in x86 x86_64; do
  g="wine-gecko-$GV-$a"
  if [[ -d "$SHARE_STAGING/gecko/$g" ]]; then cp -c -R "$SHARE_STAGING/gecko/$g" "$DEST.new/share/wine/gecko/" 2>/dev/null || cp -R "$SHARE_STAGING/gecko/$g" "$DEST.new/share/wine/gecko/"
  else
    [[ -s "$WORK/$g.tar.xz" ]] || curl -fL --retry 3 -o "$WORK/$g.tar.xz" "https://dl.winehq.org/wine/wine-gecko/$GV/$g.tar.xz" >>"$LOGF" 2>&1
    tar -xJf "$WORK/$g.tar.xz" -C "$DEST.new/share/wine/gecko/" >>"$LOGF" 2>&1 || warn "Không có Wine Gecko $GV ($a)"
  fi
done
m="wine-mono-$MV"
if [[ -d "$SHARE_STAGING/mono/$m" ]]; then cp -R "$SHARE_STAGING/mono/$m" "$DEST.new/share/wine/mono/"
else
  [[ -s "$WORK/$m-x86.tar.xz" ]] || curl -fL --retry 3 -o "$WORK/$m-x86.tar.xz" "https://github.com/wine-mono/wine-mono/releases/download/$m/$m-x86.tar.xz" >>"$LOGF" 2>&1
  tar -xJf "$WORK/$m-x86.tar.xz" -C "$DEST.new/share/wine/mono/" >>"$LOGF" 2>&1 || warn "Không có Wine Mono $MV"
fi
echo "Gecko $GV, Mono $MV: $(ls "$DEST.new/share/wine/gecko" "$DEST.new/share/wine/mono" | tr '\n' ' ')" >>"$LOGF"
xattr -dr com.apple.quarantine "$DEST.new" 2>/dev/null
rm -rf "$DEST"; mv "$DEST.new" "$DEST"
step "Xong: $("$DEST/bin/wine" --version 2>/dev/null)"
nm -gU "$DEST/lib/wine/x86_64-unix/winemac.so" 2>/dev/null | grep -c macdrv_functions | xargs -I{} echo "macdrv_functions xuất ra: {}" | tee -a "$LOGF"
