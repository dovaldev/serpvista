#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Load local fixtures instead of issuing any Google requests.
sed 's@web.load(URLRequest(.*@web.loadHTMLString(try! String(contentsOfFile: CommandLine.arguments[2], encoding: .utf8), baseURL: url)@' mac/Browser.swift > "$work/main.swift"
swiftc "$work/main.swift" -o "$work/check"
echo '<div id="search"><div id="tads"><a href="https://ads.example"><h3>Ad</h3></a></div><a href="https://a.example/"><h3>One</h3></a><a href="https://a.example/"><h3>Duplicate</h3></a><a href="https://b.example/"><h3>Two</h3></a></div>' > "$work/result.html"
url=https://www.google.com/search
for flag in --desktop --mobile; do
 result=$("$work/check" "$url" "$work/result.html" "$flag")
 test "$result" = '[{"link":"https://a.example/","title":"One"},{"link":"https://b.example/","title":"Two"}]'
 echo "$flag OK"
done
echo '<a href="/url?q=opaque"><div>First</div><div>www.example.org › paper</div></a><a href="/url?q=opaque2" hidden>Invisible</a>' > "$work/light.html"
result=$("$work/check" "$url" "$work/light.html")
test "$result" = '[{"link":"https://www.example.org/","title":"First · Solo dominio"}]'
echo "Lightweight page OK"
echo '<a href="/goto?opaque">AI link</a><a href="/goto?opaque2"><div>Site</div><div>https://b.example</div><div>Title</div></a>' > "$work/phone.html"
result=$("$work/check" "$url" "$work/phone.html" --mobile)
test "$result" = '[{"link":"https://b.example/","title":"Title · Solo dominio"}]'
echo "Mobile redirect OK"
echo '<form id="captcha-form"></form>' > "$work/verify.html"
code=0
"$work/check" "$url" "$work/verify.html" || code=$?
test "$code" = 4
echo "Verification detected"
