#!/usr/bin/env bash
# Tải các bộ cài app trong packaging/apps.lock về một thư mục và kiểm sha256.
# Dùng: packaging/fetch-apps.sh [thư_mục_đích]   (mặc định: dist/apps)
# File đã có và đúng sha256 thì không tải lại. Sai sha256 là lỗi (không đóng gói file lạ).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
OUT="${1:-${DIST_DIR:-$ROOT/dist}/apps}"
LOCK="$HERE/apps.lock"

say() { printf '\033[1;36m[apps]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[apps] error:\033[0m %s\n' "$*" >&2; exit 1; }

sha() { shasum -a 256 "$1" | awk '{print $1}'; }

mkdir -p "$OUT"
while IFS=$'\t' read -r key url want; do
  [[ -z "${key:-}" || "${key:0:1}" == "#" ]] && continue
  [[ -n "${url:-}" && -n "${want:-}" ]] || die "dòng '$key' trong apps.lock thiếu url hoặc sha256"
  f="$OUT/$key.exe"
  if [[ -s "$f" && "$(sha "$f")" == "$want" ]]; then
    say "$key: đã có"
    continue
  fi
  say "$key: tải $url"
  curl -fL --retry 3 -o "$f.part" "$url" || die "tải $key lỗi"
  got="$(sha "$f.part")"
  [[ "$got" == "$want" ]] || { rm -f "$f.part"; die "$key sha256 sai: $got (cần $want)"; }
  mv "$f.part" "$f"
done < "$LOCK"
say "Xong: $OUT"
