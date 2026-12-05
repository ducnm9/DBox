#!/usr/bin/env bash
# Build Wine from the official CrossOver source (published by CodeWeavers under the LGPL) to run DXMT
# (Direct3D 10/11 to Metal). Plain Wine Staging does not export the winemac.drv functions DXMT needs
# ("Wine has no exported symbols needed by DXMT"); the CrossOver build does.
#
# No Intel Homebrew needed (it requires sudo): the x86_64 libraries (freetype, gnutls, SDL2, vulkan...)
# come from the installed Wine Staging build (runtime/wine-staging); headers come from ARM Homebrew (headers
# are architecture-independent). Builds x86_64 under Rosetta, WoW64 (one Wine build runs 32- and 64-bit apps).
# Reference recipes: github.com/srimanachanta/winecx-dist, github.com/sowoky/osxEQL.
#
# Usage: scripts/build-wine-cx.sh [version]      (default 26.2.0)
# Output: runtime/wine-cx-<version>/bin/wine     Log: log/build-wine-cx.log
# Requires: brew install mingw-w64 bison freetype gnutls sdl2 vulkan-headers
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
# Set the install name "@rpath/<versioned file name>" on every library (then re-sign, since renaming breaks the
# signature). configure extracts the library names Wine will dlopen at run time with `otool -L | sed "s/^.*\/\(lib...\)/"`
# (aclocal.m4, WINE_CHECK_SONAME): a "/" is required before the name. The Gcenx build uses bare names ("libfreetype.dylib"),
# so configure records the whole line "libfreetype.dylib (compatibility version ...)" and Wine cannot load
# freetype/gnutls at run time. With "@rpath/..." configure records "libfreetype.6.dylib" like the Gcenx build.
for f in "$DEPS/lib"/*.dylib; do
  [[ -L "$f" ]] && continue
  install_name_tool -id "@rpath/$(basename "$f")" "$f" >>"$LOGF" 2>&1
  codesign -f -s - "$f" >>"$LOGF" 2>&1
done
# Copy in only the headers we need (other headers in ARM Homebrew may be architecture-dependent).
for h in freetype2 gnutls SDL2 vulkan vk_video; do ln -s "$BREW/include/$h" "$DEPS/include/$h"; done
fi

export PATH="$BREW/opt/bison/bin:$BREW/bin:/usr/bin:/bin:/usr/sbin:/sbin"
# Pass -arch x86_64 explicitly: /usr/bin/clang is an Xcode shim that calls the real clang without keeping
# the architecture of `arch -x86_64`, so without it the build would produce arm64.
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
export PKG_CONFIG_LIBDIR=/nonexistent   # do not let pkg-config return Homebrew's ARM libraries

# Do not pass --with-opengl: that flag requires EGL (Linux-style OpenGL). On macOS, winemac.drv
# uses OpenGL through Apple's CGL, which is built by default (Wine's D3D9 renders through this path).
step "4/6 configure (x86_64 qua Rosetta, WoW64)"
# If already configured, reuse it (make resumes where it stopped). To reconfigure: RECONFIGURE=1.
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

# Helper tools built during the build (e.g. tools/sfnt2fon, which generates fonts) link libfreetype.dylib by
# its bare name. DYLD_*_LIBRARY_PATH cannot be used (macOS strips these variables when running arch/make, which are
# SIP-protected system programs). dyld does search the current directory (the build directory),
# so put a symlink to the library there.
for f in "$DEPS/lib"/*.dylib; do ln -sf "$f" "$BUILD/$(basename "$f")"; done
step "5/6 make (khoảng 30-60 phút)"
arch -x86_64 make -j"$(sysctl -n hw.ncpu)" >>"$LOGF" 2>&1 || fail "make lỗi (xem $LOGF)"

step "6/6 Cài vào $DEST"
rm -rf "$DEST.new"; mkdir -p "$DEST.new"
arch -x86_64 make install-lib DESTDIR="$DEST.new" >>"$LOGF" 2>&1 || fail "make install-lib lỗi"
cp -a "$DEPS/lib/"*.dylib "$DEST.new/lib/"   # bundled x86_64 libraries (rpath @loader_path/../../)
# Wine Gecko (embedded browser) and Wine Mono (.NET): if missing, Wine shows a dialog offering to download them
# every time a virtual C: drive is created. Versions must match what this Wine build requires (dlls/appwiz.cpl/addons.c).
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
