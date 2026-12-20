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
 test "$result" = '{"hits":[{"link":"https://a.example/","title":"One"},{"link":"https://b.example/","title":"Two"}],"next":null}'
 echo "$flag OK"
done
echo '<a href="/url?q=opaque"><div>First</div><div>www.example.org › paper</div></a><a href="/url?q=opaque2" hidden>Invisible</a>' > "$work/light.html"
result=$("$work/check" "$url" "$work/light.html")
test "$result" = '{"hits":[{"link":"https://www.example.org/","title":"First · Solo dominio"}],"next":null}'
echo "Lightweight page OK"
echo '<a href="/goto?opaque">AI link</a><a href="/goto?opaque2"><div>Site</div><div>https://b.example</div><div>Title</div></a>' > "$work/phone.html"
result=$("$work/check" "$url" "$work/phone.html" --mobile)
test "$result" = '{"hits":[{"link":"https://b.example/","title":"Title · Solo dominio"}],"next":null}'
echo "Mobile redirect OK"
echo '<div id="search"><a href="https://a.example/"><h3>A</h3></a></div><a href="/search?q=test&amp;start=10">Next</a>' > "$work/next.html"
result=$("$work/check" "$url?q=test" "$work/next.html")
test "$result" = '{"hits":[{"link":"https://a.example/","title":"A"}],"next":10}'
echo "Pagination OK"
echo '<form id="captcha-form"></form>' > "$work/verify.html"
code=0
"$work/check" "$url" "$work/verify.html" || code=$?
test "$code" = 4
echo "Verification detected"
echo '<div id="search"></div><script>setTimeout(()=>document.querySelector("#search").innerHTML=\x27<a href="https://late.example/"><h3>Late</h3></a>\x27,2400)</script>' | sed "s/\\\\x27/'/g" > "$work/late.html"
result=$("$work/check" "$url" "$work/late.html")
[[ "$result" == *late.example* ]]
echo "Delayed rendering OK"
echo '<h1>Sign in to continue</h1><p>Sign in to verify you are a human and see more results.</p>' > "$work/login.html"
code=0
"$work/check" "$url?q=test&start=30" "$work/login.html" || code=$?
test "$code" = 6
echo "Page four sign-in detected"
