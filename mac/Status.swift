import AppKit
import SwiftUI

struct Query: Decodable, Hashable {
    let domain, term, market, city: String
    let mobile: Bool
    var device: String { mobile ? "Móvil" : "PC" }
}
struct Track: Decodable { let query: Query; let error: String; let last: Int }
struct Hit: Decodable { let link: String }
struct Scan: Decodable {
    let query: Query
    let hits: [Hit]
    let manual: Bool
    let time: String
    let measured_at: Int?
    static let legacy:DateFormatter = {
        let f=DateFormatter()
        f.locale=Locale(identifier:"en_US_POSIX")
        f.dateFormat="dd/MM/yyyy · HH:mm"
        return f
    }()
    var measured:Date? {
        if let t=measured_at,t>0 {return Date(timeIntervalSince1970:Double(t))}
        return Self.legacy.date(from:time)
    }
    var rank: Int? {
        hits.firstIndex { h in
            guard let host = URL(string:h.link)?.host?.lowercased().trimmingCharacters(in:CharacterSet(charactersIn:".")) else { return false }
            return host == query.domain || host.hasSuffix("."+query.domain)
        }.map { $0 + 1 }
    }
}
struct ProgressState:Decodable{let query:Query;let hits:[Hit];let pages:Int}
struct Monitor: Decodable {
    let progress:ProgressState?
    let next_at:Int?
    let domains: [String]?
    let tracks: [Track]
    let history: [Scan]
    let heartbeat, interval: Int
    let paused: Bool
    let login_required: Bool?
    let started: Int?
    let current: Query?
}
struct ResultRow: Identifiable {
    var id: Query { query }
    let query: Query
    let measured:Date?
    let label: String
    let top: Bool
    let found: Bool
    let error: Bool
}
struct Snapshot {
    var rows: [ResultRow] = []
    var sites: [String] = []
    var state = "Esperando datos"
    var detail = "Sin lecturas todavía"
    var active = false
    var depth:Int?
    var last = "—"
    var count = 0
    var total = 0
    var errors = 0
    init(_ monitor: Monitor? = nil) {
        guard let d=monitor else {return}
        let now=Int(Date().timeIntervalSince1970)
        let current=now-(d.started ?? 0)<45 ? d.current : nil
        var latest=[Query:Scan]()
        for scan in d.history where !scan.manual { latest[scan.query]=scan }
        last = d.history.last(where:{!$0.manual}).map{String($0.time.suffix(5))} ?? "—"
        total = d.tracks.count
        for t in d.tracks {
            let q=t.query
            if !sites.contains(q.domain) {sites.append(q.domain)}
            let scan=latest[q]
            let rank=scan?.rank
            let error = !t.error.isEmpty && current != q
            if error {errors+=1}
            if !error && t.last>0 && now-t.last<max(1,d.interval == 0 ? 60 : d.interval)*60 && current != q && scan != nil {count+=1}
            let label = current == q ? "…" : error ? "!" : rank.map{"#\($0)"} ?? scan.map{$0.hits.count>=100 ? ">100" : "\($0.hits.count)/100"} ?? "—"
            rows.append(ResultRow(query:q,measured:scan?.measured,label:label,top:(rank ?? 99)<=10,found:rank != nil,error:error))
        }
        for site in d.domains ?? [] where !sites.contains(site) { sites.append(site) }
        depth=d.progress?.hits.count
        active = current != nil
        if let q=current {
            state="Buscando en Google · Página \((d.progress?.pages ?? 0)+1)"
            detail="\(q.domain) · \(q.term) · \(q.market) · \(q.device)"
        } else if let p=d.progress,!d.paused {
            state="Pág. \(p.pages+1) · Faltan \(100-p.hits.count) para 100"
            let time=Date(timeIntervalSince1970:Double(d.next_at ?? 0)).formatted(date:.omitted,time:.standard)
            detail="Desde \(time) · \(p.query.domain) · \(p.query.term) · \(p.query.market) · \(p.query.device)"
        } else {
            state=d.paused ? (d.login_required == true ? "Google pide iniciar sesión" : "En pausa") : now-d.heartbeat>660 ? "Sin señal" : count+errors<total ? "Entre consultas" : "En espera"
            detail="\(max(0,total-count-errors)) pendientes  ·  \(errors) errores  ·  Última lectura \(last)"
        }
    }
}
final class Model: ObservableObject {
    @Published var snapshot=Snapshot()
    @Published var site=""
    let path=FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/SerpVista/monitor.json")
    var stamp:Date?
    func refresh(force:Bool=false){
        let modified=try? path.resourceValues(forKeys:[.contentModificationDateKey]).contentModificationDate
        if !force && stamp==modified && !snapshot.active {return}
        guard let data=try? Data(contentsOf:path),let d=try? JSONDecoder().decode(Monitor.self,from:data) else {snapshot=Snapshot();return}
        stamp=modified
        let fresh=Snapshot(d)
        if !fresh.sites.contains(site){ site=fresh.sites.first ?? "" }
        snapshot=fresh
    }
}
let aqua=Color(red:0.36,green:0.91,blue:0.77)
struct Summary:View {
    @ObservedObject var model:Model
    let open:()->Void
    func stat(_ label:String,_ value:String,_ color:Color)->some View {
        VStack(alignment:.leading,spacing:4){
            Text(label).font(.caption).foregroundStyle(.secondary)
            Text(value).font(.system(size:20,weight:.bold,design:.rounded)).foregroundStyle(color)
        }.frame(maxWidth:.infinity,alignment:.leading).padding(10).background(Color.white.opacity(0.06),in:RoundedRectangle(cornerRadius:10))
    }
    var body: some View {
        let s=model.snapshot
        let rows=s.rows.filter{$0.query.domain==model.site}
        let ranks=rows.filter{$0.found || $0.label.contains("100")}.count
        VStack(alignment:.leading,spacing:12){
            HStack{
                Image(nsImage:NSWorkspace.shared.icon(forFile:Bundle.main.bundlePath)).resizable().frame(width:36,height:36)
                Text("SerpVista").font(.title2.bold())
                Spacer()
                Text("Google").foregroundStyle(.secondary)
            }
            VStack(alignment:.leading,spacing:7){
                HStack{
                    if s.active {ProgressView().controlSize(.small)}else{Image(systemName:"waveform.path.ecg").foregroundStyle(aqua)}
                    Text(s.state).bold()
                    Spacer()
                    Text(s.depth.map{"\($0)/100"} ?? "\(s.count) / \(s.total)").monospacedDigit()
                }
                ProgressView(value:Double(s.depth ?? s.count),total:Double(s.depth == nil ? max(1,s.total) : 100)).tint(aqua)
                Text(s.detail).font(.caption).foregroundStyle(.secondary).lineLimit(2)
            }.padding(12).background(aqua.opacity(0.09),in:RoundedRectangle(cornerRadius:12))
            Picker("Dominio",selection:$model.site){
                ForEach(s.sites,id:\.self) { site in Text(site).tag(site) }
            }
            HStack{
                stat("Palabras",String(Set(rows.map{$0.query.term}).count),.white)
                stat("Con lectura","\(ranks)/\(rows.count)",aqua)
                stat("En top 10",String(rows.filter{$0.top && !$0.error}.count),.orange)
            }
            HStack{Text("Últimas posiciones").bold();Spacer();Text("Por dispositivo").font(.caption).foregroundStyle(.secondary)}
            ScrollView {
                LazyVStack(spacing:0){
                    ForEach(rows){item in
                        HStack{
                            VStack(alignment:.leading,spacing:2) {
                                Text(item.query.term).lineLimit(1).help(item.query.term)
                                if let date=item.measured {
                                    Text("Hace \(date,style:.relative)").environment(\.locale,Locale(identifier:"es_ES")).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                } else {
                                    Text("Sin lectura").font(.caption).foregroundStyle(.secondary)
                                }
                            }
                            Spacer()
                            Text(item.query.market).font(.caption).foregroundStyle(.secondary)
                            Image(systemName:item.query.mobile ? "iphone":"desktopcomputer").frame(width:20).help(item.query.device)
                            Text(item.label).bold().monospacedDigit().foregroundStyle(item.error ? Color.orange : item.found ? aqua : Color.secondary).frame(width:58,alignment:.trailing)
                        }.padding(.vertical,7)
                        Divider()
                    }
                }
            }.frame(height:190)
            Text("8/100 parcial · >100 fuera   ·   — pendiente   ·   ! error").font(.caption).foregroundStyle(.secondary)
            Button(action:open){Label("Abrir SerpVista",systemImage:"arrow.up.right.square").frame(maxWidth:.infinity)}.controlSize(.large).buttonStyle(.borderedProminent).tint(Color.blue)
        }.padding(18).frame(width:390).background(LinearGradient(colors:[Color(red:0.08,green:0.16,blue:0.21),Color(red:0.07,green:0.08,blue:0.13)],startPoint:.topLeading,endPoint:.bottomTrailing)).preferredColorScheme(.dark)
    }
}
final class Status: NSObject, NSApplicationDelegate {
    let item=NSStatusBar.system.statusItem(withLength:NSStatusItem.squareLength)
    let popover=NSPopover()
    let model=Model()
    var timer:Timer?
    func applicationDidFinishLaunching(_ note:Notification){
        guard let b=item.button else{return}
        b.image=NSImage(systemSymbolName:"chart.line.uptrend.xyaxis",accessibilityDescription:"SerpVista")
        b.toolTip="SerpVista · Posiciones en Google"
        b.target=self
        b.action = #selector(toggle)
        model.refresh(force:true)
        popover.behavior = .transient
        popover.contentViewController=NSHostingController(rootView:Summary(model:model,open:{[weak self] in
            self?.popover.performClose(nil)
            let app=Bundle.main.bundleURL.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            NSWorkspace.shared.open(app)
        }))
        popover.contentSize=NSSize(width:390,height:570)
        timer=Timer.scheduledTimer(withTimeInterval:2,repeats:true){[weak self] _ in
            if let self, self.popover.isShown {self.model.refresh()}
        }
        if CommandLine.arguments.contains("--preview"){
            DispatchQueue.main.asyncAfter(deadline:.now()+0.5){self.toggle()}
        }
        if CommandLine.arguments.contains("--check-menu"){
            DispatchQueue.main.asyncAfter(deadline:.now()+0.5){
                self.toggle()
                DispatchQueue.main.asyncAfter(deadline:.now()+1){
                    let size=self.popover.contentSize
                    print("shown=\(self.popover.isShown) size=\(size) sites=\(self.model.snapshot.sites.count) tracks=\(self.model.snapshot.total) icon=\(b.image != nil)")
                    exit(self.popover.isShown && size.width>300 && size.height>350 && b.image != nil ? 0 : 1)
                }
            }
        }
    }
    @objc func toggle(){
        if popover.isShown {popover.performClose(nil);return}
        guard let b=item.button else{return}
        model.refresh(force:true)
        popover.show(relativeTo:b.bounds,of:b,preferredEdge:.minY)
    }
}
let app=NSApplication.shared
app.setActivationPolicy(.accessory)
let status=Status()
app.delegate=status
app.run()
