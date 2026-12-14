#!/bin/sh
# Writes data/resources.gresource.xml from data/style.css and the bundled icons.
set -eu
cd "$(dirname "$0")/.."
BASE=$(sed -n 's/^pub const RESOURCE_BASE: &str = "\(.*\)";/\1/p' src/main.rs)
{
  echo '<?xml version="1.0" encoding="UTF-8"?>'
  echo '<gresources>'
  echo "  <gresource prefix=\"$BASE\">"
  echo '    <file alias="style.css">style.css</file>'
  for f in data/icons/scalable/actions/*.svg; do
    n=${f#data/}
    echo "    <file preprocess=\"xml-stripblanks\" alias=\"$n\">$n</file>"
  done
  echo '  </gresource>'
  echo '</gresources>'
} > data/resources.gresource.xml
