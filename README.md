# SerpVista

SerpVista is an experimental Google rank tracker for macOS. It runs locally, keeps search history on your Mac, and compares desktop and simulated mobile results across markets. The dashboard uses Rust and [GPUI Kit](https://github.com/longbridge/gpui-kit), inspired by the native stack in [midulive](https://github.com/midudev/midulive). Small Swift helpers provide WebKit and the macOS menu bar.

The app currently has a Spanish interface. It does not require Chrome, Search Console, a third-party rank tracking subscription, or a hosted backend.

## Build and install

Tested on Apple Silicon. Use macOS 14 or later, Xcode with command line tools, and rustup. The repository pins Rust in `rust-toolchain`.

```sh
cargo test --release --locked
./mac/test-browser.sh
./mac/build.sh
python3 mac/test-chrome.py
node mac/test-extension.mjs
./mac/install.sh
```

The tests use local fixtures. To try the dashboard without the background jobs, skip the install step and run `open dist/SerpVista.app`.

The installer places an ad hoc signed build in `~/Applications/SerpVista.app` and registers three per-user LaunchAgents for search, competition reports and the menu bar. Close the dashboard before upgrading. The installer backs up the previous application and agent definitions under the app's data directory. No administrator access is required.

## Track a site

1. Open the tracking view. Enter a domain, a search term, and a language and country code such as `en-US`, `en-CA`, `fr-CA`, or `es-ES`. The optional city is appended to the query.
2. Add one device and market, or use the four-way shortcut to add both desktop and mobile in the US and Canada. Existing combinations are skipped.
3. Choose a domain in the sidebar. The overview compares the latest automatic readings for the US and Canada. Other markets are available in the tracking view. Click a rank to inspect the links behind it.
4. Use the priority action to put a query next in line after the current search. This respects the same pacing as scheduled work. The queue indicator is global even when a domain is selected.
5. The chart icon in the macOS menu bar opens a separate summary. Closing the dashboard leaves the menu and scheduled work available.

You can also request Google autocomplete suggestions or paste ordered URLs from the clipboard, one per line. Suggestions do not measure search volume. Manual readings are marked separately in the CSV export. Exports follow the selected domain.

You can save an empty domain from the sidebar and add its terms later. Edit a tracked combination to change the query, market, city, or device. The old readings keep their original query. The ideas view lets you edit a suggestion or add it to both devices in both North American markets.

## Automatic competition reports

Installation enables a local comparison queue. Every three minutes a separate job processes at most one tracked combination of domain, keyword, market, city and device with a saved automatic reading. Partial readings can supply candidates. The job waits at least 24 hours and requires a newer reading before refreshing the same combination. It reuses extracted public page data and failures for 24 hours. Reports remain on disk. No API key or AI credits are used.

The competitor view lists queued items, pending searches and saved reports by domain. Pause automatic comparisons there if needed. A manual monitor pause also suspends scheduling. A Google verification block only stops new searches, so existing readings remain usable. A running comparison may finish after pausing.

## Compare public pages

Click a result in the overview and open the competitor view. Analyze the current query or copy a list of public HTTPS URLs, one per line, including your own landing page. The comparison uses the first five distinct competing hosts and one page per host. Use additional lists for other pages. It falls back to your homepage if no matching URL is present. A homepage is labeled separately because Google may have hidden the actual landing URL.

The local reader makes sequential requests with a dedicated user agent. It checks robots.txt, pins a public IPv4 address, skips redirects, removes query strings and fragments, and does not run JavaScript or use browser cookies. Use direct, public URLs only. Blocked sites, large responses and pages that require JavaScript may be missing. Each report is saved as plain text in `~/Library/Application Support/SerpVista/Informes`.

The report compares a sample of titles, headings, descriptions and paragraphs. Frequent terms are weighted toward titles and main headings. A term missing from the sample might appear elsewhere on the page. These observations cannot establish competitor search traffic, keyword rankings or the cause of a ranking difference.

## Optional AI assistant

Open the AI view and enter a [Command Code Provider API](https://commandcode.ai/docs/provider) key in the secure macOS dialog. The helper uses the macOS Keychain. You can replace or remove the local key in that dialog. To revoke it, use Command Code. Never commit a key or paste it into a keyword field.

On request, DeepSeek V4.1 Flash can suggest terms or recommend SEO actions. Idea generation sends the seed (including domain, term, market, optional city and device) and up to 100 unique terms to exclude. Rank analysis sends the seed and up to 100 tracked combinations for that domain with their latest automatic rank, result count and error flag to Command Code. Each standalone request uses a fresh session ID. These two actions exclude result links, titles and other domains. The separate competitor prioritization action sends the displayed comparison report, including page URLs and public excerpts, to the provider and appends the suggested experiments to the local report. Provider access and credits may be required. The scheduler never calls AI. Suggestions require your action before tracking, and AI cannot change rankings or handle verification.

To check local Keychain operations without provider traffic, run `dist/SerpVista.app/Contents/MacOS/Assistant selftest` after building. The test uses a temporary random account.

## How to read a rank

- `#17` means the first matching hostname or subdomain was the 17th unique result identified by the reader.
- `>100` means 100 unique results were read without a match.
- A smaller count without a match is partial. For example, 8 of 100 means only eight results were observed. It does not establish a rank of 9 or a position outside the top 100.

For a private rolling report, put one tracked hostname in `~/Library/Application Support/SerpVista/report-domain.txt`. The monitor atomically replaces `rank-report.csv` in the same folder after page attempts. Run the binary with `--report` for an immediate snapshot. Remove the configuration file to disable updates. The report separates live depth from saved automatic results. A blank rank is unknown unless the saved depth reached 100. Page evidence uses requested offset, extracted links and newly counted links. Older scans have no page breakdown. The engine is recorded for new scans. Rank changes are suppressed when engines differ or only one reading contains hostname-only results.

The reader follows available result pages, stopping on a match, 100 unique results, no new results, missing navigation, or a 20-page safety limit. Page offsets do not count as results. The overview bars show the fraction of 100 results read. The reader ignores URL fragments and common campaign parameters when checking for duplicates. When a redirect hides its destination, the reader uses the displayed domain and title. Those links open the site's homepage. Google layouts, ads, search features, duplicate links, and changes between pages can affect the count. Results are observations from this Mac, not an official or guaranteed ranking.

## Scheduling and verification

The dashboard and menu bar show the age of the latest saved automatic reading for each keyword, country and device. Older readings have minute precision. The queue number reflects the current schedule and can change when a search is prioritized. During a search, the global bar tracks unique results out of 100. Open the live reading to inspect links as each page arrives. The countdown gives the earliest next request. The estimate extrapolates the average page yield and scheduler delay, and a match, verification or end of pagination can change it.

Chrome offers an optional one-hour fast session from the sidebar or `--fast-hour`. It reuses one native port for sequential requests with a 5–6 second target between starts. Slow pages can take longer. Verification pauses the session for manual intervention and error cooldowns still apply. The session expires even if the dashboard is closed. Use the same button to end it early.

After a verification, the scheduler increases the minimum time between new page requests to 30, 60, 120 and finally 180 seconds for repeated challenges. Normal mode always waits at least 90 seconds. Reading a page already verified in Chrome does not require waiting for a new request. After 30 successful pages with new links the scheduler goes down one level, keeping a 30-second floor in the current fast session. A new fast session can reset this floor after an hour without verification and 30 clean pages. Pauses and slower responses can extend these intervals. No schedule guarantees that Google will stop requesting verification.

By default, the monitor checks for work every 30 seconds. It starts at most one scheduled results page per check, with a minimum of 90 seconds between requests. It saves progress between pages and exits while idle. After an interruption longer than the one-hour scan window, it starts that search over to avoid combining stale pages.

The default 60-minute interval is the minimum time before a finished query becomes eligible again. It is not a deadline for the entire queue. Large queues can take many hours. The Mac must be awake and the user signed in.

For a blank page, WebKit checks the rendered document again after three seconds. A failed page gets one delayed retry after five minutes while keeping earlier pages. A second failure preserves any partial reading.

## Use an existing Chrome session

The installer registers a native messaging host for this extension only. To switch the reader from WebKit to Chrome 120 or newer, load the local extension in one regular Chrome profile:

1. Choose Connect Chrome in the dashboard to reveal the folder. In that profile, open `chrome://extensions`, enable Developer mode, select Load unpacked and choose `~/Library/Application Support/SerpVista/Chrome`. Reload the extension after upgrading.
2. On first connection, a search waiting for WebKit sign-in retries in the existing Chrome session. A manual pause stays in place. If Google still requires sign-in, choose your account using the extension or the dashboard sign-in button. Returning to the Google homepage in the tab opened by the extension within 15 minutes requests a retry after the cooldown. SerpVista comes to the foreground and acknowledges the return. The callback alone cannot prove authentication. The next search tests whether the session works. If Google supplies a numeric account index, the extension keeps it in Chrome session storage for subsequent searches. Google handles sign-in. The dashboard requires an active extension connection before opening the account chooser. If the redirect does not return there, choose Resume after signing in. The separate search button opens the original query and offset.
3. Keep that Chrome profile open. Chrome alarms request work every 30 seconds. The dashboard can be closed. WebKit stops scheduling as soon as the extension connects. An in-progress WebKit search restarts from page one to avoid mixing sessions. Closing Chrome stops new search pages until Chrome reopens.

The extension uses Chrome native messaging, alarms, session storage, scripting and a tab-specific header rule for mobile simulation. It requests host access to www.google.com. Automatic reads are limited to tabs the extension creates. Clicking the toolbar button on a matching desktop results page also lets the extension use that page for the pending search. It has no access to account pages or the cookies API. Chrome applies its existing session. Searches can appear in browser history and affect personalization. Mobile mode changes the request headers, not the physical device. No remote debugging port or browser profile export is needed.

A verification request pauses the queue. Complete it yourself in the challenge tab. When Chrome detects readable results for the same query and offset in the challenge tab, the extension supplies that page to the native host without requesting it again. It checks again when the dedicated tab is activated or replaced and on the next monitor alarm if results were not ready at page load. Keep the challenge tab open until the results appear. The native host releases the verification delay for that checkpoint. The toolbar button is a manual fallback. A manual dashboard resume, login and unrelated errors retain their existing cooldowns. Google can still restrict pagination. Older checkpoints restart after one hour. Manual URL readings remain separate. SerpVista does not solve CAPTCHAs.

[Google restricts automated rank checking](https://developers.google.com/search/docs/essentials/spam-policies#machine-generated-traffic). Only enable automated queries with the provider's permission. Service availability is not guaranteed.

## Privacy and limitations

Search terms, market preferences, and your network IP are visible to Google. The country setting is a preference. It does not change your IP or GPS location. Mobile mode uses an iPhone user agent and viewport. WebKit uses its own session.

The latest 5,000 readings are stored in `~/Library/Application Support/SerpVista/monitor.json`. The history view shows the latest 200 matching readings. Keep this file and CSV exports private.

## Disable background jobs

```sh
for job in menu monitor competition; do
  label="com.dovaldev.serpvista.$job"
  launchctl bootout "gui/$(id -u)/$label"
  mv "$HOME/Library/LaunchAgents/$label.plist" "$HOME/Library/Application Support/SerpVista/$job.disabled.plist"
done
```

You can then remove the application in Finder. This keeps local history intact.

## License

Original code is available under the MIT license. GPUI Kit and its dependencies retain their respective licenses. Dashboard icons come from the Lucide catalog bundled with GPUI Kit. SerpVista is independent of Google, midulive, and WhatsMySerp.
