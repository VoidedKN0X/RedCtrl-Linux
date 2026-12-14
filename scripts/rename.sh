#!/bin/sh
# Renames the app in one go (display name, technical names, app id, files):
#   sh scripts/rename.sh NewName      e.g. sh scripts/rename.sh FooCtrl
# The display name and the technical name are the same word here; a display name with characters
# that can't be in file names (like "/") goes only into APP_NAME in src/main.rs and Name= in the
# .desktop file, by hand afterwards. Run on a clean checkout, then build and test.
set -eu
cd "$(dirname "$0")/.."
OLD=$(sed -n 's/^pub const APP_NAME: &str = "\(.*\)";/\1/p' src/main.rs)
NEW=$1
case $NEW in *[!A-Za-z0-9]*|"") echo "letters and digits only" >&2; exit 2 ;; esac
old_lc=$(echo "$OLD" | tr 'A-Z' 'a-z'); new_lc=$(echo "$NEW" | tr 'A-Z' 'a-z')
old_uc=$(echo "$OLD" | tr 'a-z' 'A-Z'); new_uc=$(echo "$NEW" | tr 'a-z' 'A-Z')
git ls-files | grep -v '\.png$' | while read -r f; do
  sed -i "s/$OLD/$NEW/g; s/$old_lc/$new_lc/g; s/$old_uc/$new_uc/g" "$f"
done
for f in $(git ls-files | grep "$OLD"); do git mv "$f" "$(echo "$f" | sed "s/$OLD/$NEW/g")"; done
sh scripts/gresource.sh
echo "renamed $OLD -> $NEW; check README and the icon, then rebuild"
