import AppKit
import WebKit

// The helper has its own WebKit storage. No access to Safari or Chrome profiles.
final class Browser: NSObject, WKNavigationDelegate, NSWindowDelegate {
    let interactive = CommandLine.arguments.contains("--show")
    let phone = CommandLine.arguments.contains("--mobile")
    var web: WKWebView!
    var window: NSWindow!
    var generation = 0
    var verifiedResults = false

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
    func windowWillClose(_ notification: Notification) { exit(verifiedResults ? 10 : 0) }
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
            verifiedResults = false
        }
        generation += 1
        extract(webView, generation, false)
    }
    func extract(_ webView: WKWebView, _ current: Int, _ retry: Bool) {
        DispatchQueue.main.asyncAfter(deadline: .now() + (retry ? 3.0 : 1.5)) {
            guard current == self.generation, !webView.isLoading else { return }
            webView.evaluateJavaScript(#"""
            (() => {
              if (location.pathname.startsWith('/sorry') || location.host.startsWith('consent.') ||
                  document.querySelector('#captcha-form,form[action*="consent.google"],#recaptcha')) return 'verify';
              if (location.hostname==='accounts.google.com') return 'login';
              if(location.hostname !== 'www.google.com' || location.pathname !== '/search') return 'unknown';
              const message=document.body.innerText.trim().slice(0,600);
              if (/^(sign in to continue|inicia sesi[oó]n para continuar|iniciar sesi[oó]n para continuar|connectez-vous pour continuer)/i.test(message) ||
                  /sign in to verify you.re a human and see more results/i.test(message)) return 'login';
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
              // Lightweight Google pages use redirect links with two lines instead of headings.
              if (!hits.length) {
                for (const a of document.links) {
                  if (!a.getClientRects().length || a.closest('#tads,#bottomads,[data-text-ad],[data-ta-slot]')) continue;
                  const redirect = new URL(a.href);
                  const internal = redirect.hostname === 'www.google.com';
                  if (internal && !['/url','/goto'].includes(redirect.pathname)) continue;
                  const lines = a.innerText.split(/\n/).map(x=>x.trim()).filter(Boolean);
                  if (lines.length < 2 || (!internal && !a.querySelector('[role=heading],h3'))) continue;
                  const domain = lines.slice(1).join(' ').match(/(?:^|\s)(?:https?:\/\/)?([a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,})(?=[\s/›]|$)/i);
                  if (!domain) continue;
                  // Some Google redirects have opaque destinations. Use only the displayed
                  // hostname for ranking, never attempt to recover the hidden URL.
                  let u, label = (lines.length >= 3 && lines[1].startsWith('http') ? lines[2] : lines[0]).slice(0,240);
                  try { u = internal ? new URL(redirect.searchParams.get('q') || redirect.searchParams.get('url')) : redirect }
                  catch { u = new URL('https://' + domain[1]); label += ' · Solo dominio' }
                  if (!/^https?:$/.test(u.protocol) || /(^|\.)(google|googleadservices)\.com$/.test(u.hostname) || seen.has(a.href)) continue;
                  seen.add(a.href);
                  hits.push({link:u.href,title:label});
                }
              }
              const offset = Number(new URL(location.href).searchParams.get('start') || 0);
              let next = null;
              for (const a of document.links) {
                const u = new URL(a.href, location.href);
                const n = Number(u.searchParams.get('start'));
                if (u.origin===location.origin && u.pathname==='/search' &&
                    u.searchParams.get('q')===new URL(location.href).searchParams.get('q') &&
                    Number.isInteger(n) && n>offset && n<=offset+10 && (!next || n<next)) next=n;
              }
              // Mobile may expose a "more results" button instead of an anchor.
              if (!next && Array.from(document.querySelectorAll('button,[role=button]')).some(b=>
                  b.getClientRects().length && /^(more (search )?results|más resultados( de búsqueda)?|plus de résultats)$/i.test((b.innerText||b.getAttribute('aria-label')||'').trim()))) next=offset+10;
              return JSON.stringify({hits:hits.slice(0,30),next});

            })()
            """#) { value, _ in
                guard current == self.generation else { return }
                if !retry, let value=value as? String, value.hasPrefix(#"{"hits":[]"#) {
                    self.extract(webView, current, true)
                    return
                }
                if self.interactive {
                    if value as? String == "login" { self.window.title="SerpVista · Google pide iniciar sesión para continuar";return }
                    guard let page=webView.url, let start=URL(string:CommandLine.arguments[1]),
                          let initial=URLComponents(url:start,resolvingAgainstBaseURL:false)?.queryItems,
                          let actual=URLComponents(url:page,resolvingAgainstBaseURL:false)?.queryItems,
                          initial.first(where:{$0.name=="q"})?.value==actual.first(where:{$0.name=="q"})?.value,
                          (initial.first(where:{$0.name=="start"})?.value ?? "0") == (actual.first(where:{$0.name=="start"})?.value ?? "0"),
                          current == self.generation, let text=value as? String,
                          let bytes=text.data(using:.utf8),
                          let obj=try? JSONSerialization.jsonObject(with:bytes) as? [String:Any],
                          let hits=obj["hits"] as? [[String:String]], !hits.isEmpty else{return}
                    self.verifiedResults=true
                    self.window.title = "SerpVista · Resultados disponibles · Cierra para volver"
                    return
                }
                guard let text = value as? String else { exit(3) }
                if text == "login" { exit(6) }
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
