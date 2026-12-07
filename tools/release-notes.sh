#!/usr/bin/env bash
# Release notes for a tag, from the commits since the previous tag (CI's release job):
#   tools/release-notes.sh v0.4.0 > notes.md
#
# Commit subjects read "type: 说明" or "type(scope): 说明" (Conventional Commits), written for
# users, and are sorted by type:
#   feat, perf    -> 功能
#   fix           -> 修复
#   anything else -> 其他 (docs, ci, build, refactor, test, chore, and subjects without a type)
# "chore(release): …" (the version bump) is left out. "type!: …" marks a change that doesn't
# work with older versions: listed with 「不兼容」 in front.
# Commits from before this convention take their entries from tools/release-notes-overrides.txt.
set -euo pipefail
tag=${1:?usage: tools/release-notes.sh TAG}
root=$(cd "$(dirname "$0")/.." && pwd)
overrides=$root/tools/release-notes-overrides.txt
prev=$(git describe --tags --abbrev=0 --match 'v*' "$tag^" 2>/dev/null || true)
range=$tag
[[ -n $prev ]] && range=$prev..$tag

feat=()
fix=()
other=()
add() {
  local s=$1 re='^([a-z]+)(\([^)]*\))?(!)?:[[:space:]]*(.+)$'
  if [[ $s =~ $re ]]; then
    local type=${BASH_REMATCH[1]} scope=${BASH_REMATCH[2]} bang=${BASH_REMATCH[3]} text=${BASH_REMATCH[4]}
    [[ $type == chore && $scope == "(release)" ]] && return 0
    [[ -n $bang ]] && text="**不兼容**：$text"
    case $type in
      feat | perf) feat+=("$text") ;;
      fix) fix+=("$text") ;;
      *) other+=("$text") ;;
    esac
  else
    other+=("$s")
  fi
}

while IFS=$'\t' read -r sha subject; do
  mapped=
  if [[ -f $overrides ]]; then
    mapped=$(awk -v sha="$sha" '
      /^[[:space:]]*(#|$)/ { next }
      index(sha, $1) == 1 { $1 = ""; sub(/^[[:space:]]+/, ""); print }' "$overrides")
  fi
  if [[ -n $mapped ]]; then
    while IFS= read -r line; do add "$line"; done <<<"$mapped"
  else
    add "$subject"
  fi
done < <(git log --reverse --no-merges --format='%H%x09%s' "$range")

section() {
  local title=$1
  shift
  [[ $# -gt 0 ]] || return 0
  printf '## %s\n\n' "$title"
  printf -- '- %s\n' "$@"
  printf '\n'
}
section 功能 ${feat[@]+"${feat[@]}"}
section 修复 ${fix[@]+"${fix[@]}"}
section 其他 ${other[@]+"${other[@]}"}

cat <<'EOF'
## 下载

- **Windows**：`uulan-windows-x64-setup.exe` 安装版（推荐）。默认装上系统服务，对方电脑锁屏、在登录界面或弹出 UAC 授权窗口时也能看到和操作；已经装过的，运行新版安装程序就是更新，设置都保留。
  `uulan-windows-x64.exe` 是免安装版：没有系统服务时，对方锁屏或弹出 UAC 窗口后这边会看不到画面，可以在 uulan 的「本机」页点「安装服务」补上。
- **Mac**（Apple 芯片，macOS 14 及以上）：`uulan-macos-arm64.pkg` 安装包（推荐，安装和更新都用它）：会先退出正在运行的 uulan，装到「应用程序」，再自动打开。`uulan-macos-arm64.zip` 是解压即用的版本。
  这两个文件都没有 Apple 开发者签名：第一次打开会被拦下，到「系统设置 › 隐私与安全性」点「仍要打开」。第一次使用要允许「屏幕录制」和「辅助功能」，在「本机」页打开「允许被控」后 uulan 会提示；以后更新会保留这两项权限，不用重新允许（从签名还不固定的旧版本更新过来时，要再允许一次）。
EOF

repo=${GITHUB_REPOSITORY:-}
if [[ -z $repo ]]; then
  repo=$(git remote get-url origin 2>/dev/null | sed -E 's#^(git@github\.com:|https://github\.com/)##; s#\.git$##')
fi
if [[ -n $prev && -n $repo ]]; then
  printf '\n**完整变更**：https://github.com/%s/compare/%s...%s\n' "$repo" "$prev" "$tag"
fi
