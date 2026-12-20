import AppKit
import WebKit

// The helper has its own WebKit storage. No access to Safari or Chrome profiles.
final class Browser: NSObject, WKNavigationDelegate, NSWindowDelegate {
    let interactive = CommandLine.arguments.contains("--show")
    let phone = CommandLine.arguments.contains("--mobile")
    var web: WKWebView!
    var window: NSWindow!
    var generation = 0

    func run() {
        guard CommandLine.arguments.count > 1, let url = URL(string: CommandLine.arguments[1]), url.scheme == "https",
              url.host == "www.google.com", url.path == "/search" else { exit(2) }
        let config = WKWebViewConfiguration()
        let rect = NSRect(x: 0, y: 0, width: phone ? 390 : 1190, height: 760)
        web = WKWebView(frame: rect, configuration: config)
        if phone {
            web.customUserAgent = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"
        }
        web.navigationDelegate = self
        if interactive {
            NSApp.setActivationPolicy(.regular)
            window = NSWindow(contentRect: rect, styleMask: [.titled,.closable,.resizable], backing: .buffered, defer: false)
            window.title = "SerpVista · Google · Cierra esta ventana al terminar"
            window.delegate = self
            window.contentView = web
            window.center()
            window.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
        } else {
            NSApp.setActivationPolicy(.prohibited)
            DispatchQueue.main.asyncAfter(deadline: .now()+25) { exit(3) }
        }
        web.load(URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 20))
        NSApp.run()
    }
    func windowWillClose(_ notification: Notification) { exit(0) }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        if !interactive && (error as NSError).code != NSURLErrorCancelled { exit(3) }
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        if interactive {
            let page = webView.url
            let verification = page?.path.hasPrefix("/sorry") == true
            let consent = page?.host?.hasPrefix("consent.") == true
            let status = verification ? "Verificación" : (consent ? "Consentimiento" : "Google")
            window.title = "SerpVista · " + status + " · Cierra esta ventana al terminar"
            return
        }
        generation += 1
        let current = generation
        DispatchQueue.main.asyncAfter(deadline: .now()+1.5) {
            guard current == self.generation, !webView.isLoading else { return }
            webView.evaluateJavaScript(#"""
            (() => {
              if (location.pathname.startsWith('/sorry') || location.host.startsWith('consent.') ||
                  document.querySelector('#captcha-form,form[action*="consent.google"],#recaptcha')) return 'verify';
              if(location.hostname !== 'www.google.com' || location.pathname !== '/search') return 'unknown';
              const hits = [], seen = new Set();
              for(const title of document.querySelectorAll('#rso h3, #search h3, #main [role=heading][aria-level="3"], #main h3')) {
                const a = title.closest('a[href]');
                if (!a || !title.getClientRects().length || a.closest('#tads,#bottomads,[data-text-ad],[data-ta-slot],g-scrolling-carousel')) continue;
                let u = new URL(a.href);
                if (u.hostname==='www.google.com' && u.pathname==='/url') {
                  try { u = new URL(u.searchParams.get('q') || u.searchParams.get('url')) } catch {continue}
                }
                if (!/^https?:$/.test(u.protocol) || /^(www\.google\.com|.*googleadservices\.com)$/.test(u.hostname) || seen.has(u.href)) continue;
                seen.add(u.href);
                hits.push({link:u.href,title:title.innerText.slice(0,240)});
              }
              return JSON.stringify(hits.slice(0,30));
            })()
            """#) { value, _ in
                guard let text = value as? String else { exit(3) }
                if text == "verify" { exit(4) }
                if text == "unknown" { exit(5) }
                print(text)
                exit(0)
            }
        }
    }
}
let app = NSApplication.shared
let browser = Browser()
browser.run()
