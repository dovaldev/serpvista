# SerpVista

SerpVista is an experimental Google rank tracker for macOS. It runs locally, keeps search history on your Mac, and compares desktop and simulated mobile results across markets. The dashboard uses Rust and [GPUI Kit](https://github.com/longbridge/gpui-kit), inspired by the native stack in [midulive](https://github.com/midudev/midulive). Small Swift helpers provide WebKit and the macOS menu bar.

The app currently has a Spanish interface. It does not require Chrome, Search Console, a third-party rank tracking subscription, or a hosted backend.

## Build and install

Tested on Apple Silicon. Use macOS 14 or later, Xcode with command line tools, and rustup. The repository pins Rust in `rust-toolchain`.

```sh
cargo test --release --locked
./mac/test-browser.sh
./mac/build.sh
./mac/install.sh
```

The tests use local fixtures. To try the dashboard without the background jobs, skip the install step and run `open dist/SerpVista.app`.

The installer places an ad hoc signed build in `~/Applications/SerpVista.app` and registers two per-user LaunchAgents. One checks the queue and the other provides the menu bar summary. Close the dashboard before upgrading. The installer backs up the previous application and agent definitions under the app's data directory. No administrator access is required.

## Track a site

1. Open the tracking view. Enter a domain, a search term, and a language and country code such as `en-US`, `en-CA`, `fr-CA`, or `es-ES`. The optional city is appended to the query.
2. Add one device and market, or use the four-way shortcut to add both desktop and mobile in the US and Canada. Existing combinations are skipped.
3. Choose a domain in the sidebar. The overview compares the latest automatic readings for the US and Canada. Other markets are available in the tracking view. Click a rank to inspect the links behind it.
4. Use the priority action to put a query next in line after the current search. This respects the same pacing as scheduled work. The queue indicator is global even when a domain is selected.
5. The chart icon in the macOS menu bar opens a separate summary. Closing the dashboard leaves the menu and scheduled work available.

You can also request Google autocomplete suggestions or paste ordered URLs from the clipboard, one per line. Suggestions do not measure search volume. Manual readings are marked separately in the CSV export. Exports follow the selected domain.

## How to read a rank

- `#17` means the first matching hostname or subdomain was the 17th unique result identified by the reader.
- `>100` means 100 unique results were read without a match.
- A smaller count without a match is partial. For example, 8 of 100 means only eight results were observed. It does not establish a rank of 9 or a position outside the top 100.

The reader follows available result pages, stopping on a match, 100 unique results, no new results, missing navigation, or a 20-page safety limit. Page offsets do not count as results. When a redirect hides its destination, the reader uses the displayed domain and title. Those links open the site's homepage. Google layouts, ads, search features, duplicate links, and changes between pages can affect the count. Results are observations from this Mac, not an official or guaranteed ranking.

## Scheduling and verification

The monitor checks for work every 30 seconds. It starts at most one scheduled results page per check, with a minimum of 90 seconds between requests. It saves progress between pages and exits while idle. After an interruption longer than the one-hour scan window, it starts that search over to avoid combining stale pages.

The default 60-minute interval is the minimum time before a finished query becomes eligible again. It is not a deadline for the entire queue. Large queues can take many hours. The Mac must be awake and the user signed in.

If Google requests consent or verification, the queue pauses. Open the verification window, complete the step yourself, and close it once results are visible. A recognized results page allows the dashboard to resume the queue. Otherwise use the resume button after verification. The monitor waits at least five minutes from the challenge before making another scheduled request. It does not solve CAPTCHAs. Notifications depend on macOS permissions.

[Google restricts automated rank checking](https://developers.google.com/search/docs/essentials/spam-policies#machine-generated-traffic). Only enable automated queries with the provider's permission. Service availability is not guaranteed.

## Privacy and limitations

Search terms, market preferences, and your network IP are visible to Google. The country setting is a preference. It does not change your IP or GPS location. Mobile mode uses an iPhone user agent and viewport. WebKit uses its own session.

The latest 5,000 readings are stored in `~/Library/Application Support/SerpVista/monitor.json`. The history view shows the latest 200 matching readings. Keep this file and CSV exports private.

## Disable background jobs

```sh
for job in menu monitor; do
  label="com.dovaldev.serpvista.$job"
  launchctl bootout "gui/$(id -u)/$label"
  mv "$HOME/Library/LaunchAgents/$label.plist" "$HOME/Library/Application Support/SerpVista/$job.disabled.plist"
done
```

You can then remove the application in Finder. This keeps local history intact.

## License

Original code is available under the MIT license. GPUI Kit and its dependencies retain their respective licenses. Dashboard icons come from the Lucide catalog bundled with GPUI Kit. SerpVista is independent of Google, midulive, and WhatsMySerp.
