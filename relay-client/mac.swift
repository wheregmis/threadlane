// The Mac app's own relay client for iPhones, so that a phone needs no Node.js here. Threadlane starts it, see
// blood/phonelink.blood, reads its lines of JSON and closes its input to end it. It shares its files with cli.mjs.
//
//   threadlane-phone-relay login ADDRESS    sign this Mac in with the browser
//   threadlane-phone-relay invite           show the QR code for one iPhone until it has connected
//   threadlane-phone-relay remove NAME      shut an iPhone out
//   threadlane-phone-relay serve BOARD      connect the paired iPhones with the phone switch of a board
import CoreImage.CIFilterBuiltins
import Foundation
import Network

struct Owner: Codable {
    struct Keys: Codable { let priv, pub: String }
    let url, space, token: String
    var keys: Keys?
}

/// hub-NAME.json. `phone` tells it from a worker, and `until` stands there until the iPhone has connected once.
struct Phone: Codable {
    let url, space, token, peer, key: String
    var phone: Bool?
    var until: Double?
    var pairing: Pairing { Pairing(url: url, space: space, peer: peer, key: key, token: token) }
}

let environment = ProcessInfo.processInfo.environment
let folder = URL(fileURLWithPath: environment["THREADLANE_CLOUD_DIR"] ?? (environment["THREADLANE_RELAY_HOME"] ?? NSHomeDirectory()) + "/.threadlane-cloud")

func say(_ line: some Encodable) { FileHandle.standardOutput.write(try! JSONEncoder().encode(line) + Data("\n".utf8)) }

/// Only this person may read what is in there.
func checkPrivate(_ path: String) throws {
    var about = stat()
    guard lstat(path, &about) == 0, about.st_uid == getuid(), about.st_mode & 0o077 == 0, about.st_mode & S_IFMT != S_IFLNK else {
        throw RelayError("\(path) must be private and owned by you.")
    }
}
func load<T: Decodable>(_ file: String) throws -> T {
    let path = folder.appendingPathComponent(file)
    try checkPrivate(path.path)
    return try JSONDecoder().decode(T.self, from: Data(contentsOf: path))
}
/// A new file, or with `over` one in place of another. Never one that others could read for a moment.
func save(_ file: String, _ value: some Encodable, over: Bool = false) throws {
    let path = folder.appendingPathComponent(file).path, part = over ? "\(path).\(getpid())" : path
    let to = open(part, O_WRONLY | O_CREAT | O_EXCL, 0o600)
    guard to >= 0 else { throw RelayError("Cannot write \(part).") }
    let handle = FileHandle(fileDescriptor: to, closeOnDealloc: true)
    do {
        try handle.write(contentsOf: JSONEncoder().encode(value) + Data("\n".utf8))
        if over, rename(part, path) != 0 { throw RelayError("Cannot write \(path).") }
    } catch { unlink(part); throw error }
}
func exists(_ file: String) -> Bool { access(folder.appendingPathComponent(file).path, F_OK) == 0 }
func forget(_ file: String) { unlink(folder.appendingPathComponent(file).path) }

/// `invite` and `serve` both change a new phone's file, so they take turns.
func alone<T>(_ body: () throws -> T) throws -> T {
    let lock = open(folder.appendingPathComponent("phones.lock").path, O_RDWR | O_CREAT | O_CLOEXEC, 0o600)
    guard lock >= 0, flock(lock, LOCK_EX) == 0 else { throw RelayError("Cannot write to \(folder.path).") }
    defer { close(lock) }
    return try body()
}

func isName(_ name: String) -> Bool { name.range(of: "^[A-Za-z0-9_][A-Za-z0-9_-]{0,63}$", options: .regularExpression) != nil && name != "Local" }

/// The iPhones that were paired or invited here, by name.
func phones() -> [String: Phone] {
    var found: [String: Phone] = [:]
    for file in (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? [] where file.hasPrefix("hub-") && file.hasSuffix(".json") {
        let name = String(file.dropFirst(4).dropLast(5))
        if isName(name), let one: Phone = try? load(file), one.phone == true { found[name] = one }
    }
    return found
}

func login(_ address: String) async throws {
    guard !exists("owner.json") else { throw RelayError("This Mac is signed in to a relay already.") }
    let key = AgreementKey(), url = try relayOrigin(address)
    // PKCS8, as Node keeps it: this and the 32 bytes of the key.
    let secret = Data([0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x04, 0x22, 0x04, 0x20]) + key.rawRepresentation
    let owner = Owner(url: url, space: randomHex(16), token: randomHex(32), keys: .init(priv: base64url(secret), pub: base64url(der(key))))
    let host = ProcessInfo.processInfo.hostName.split(separator: ".").first.map(String.init) ?? "Mac"
    let name = String(host.map { $0.isASCII && ($0.isLetter || $0.isNumber) ? $0 : "-" }.prefix(64)).trimmingCharacters(in: ["-"])
    let link = relayLogin(url, ["role": "hub", "id": owner.space, "name": isName(name) ? name : "Mac", "pub": owner.keys!.pub, "hash": digest(owner.token)])
    say(["link": link.absoluteString])
    if environment["THREADLANE_NO_BROWSER"] == nil { _ = try? Process.run(URL(fileURLWithPath: "/usr/bin/open"), arguments: [link.absoluteString]) }
    _ = try await relayApproval("\(url)/v1/spaces/\(owner.space)/peers", token: owner.token)
    try save("owner.json", owner)
    say(["done": true])
}

/// The squares of a QR code, a line for each row with 1 for a dark one.
func squares(_ text: String) throws -> [String] {
    let filter = CIFilter.qrCodeGenerator()
    filter.message = Data(text.utf8)
    filter.correctionLevel = "L"
    guard let image = filter.outputImage else { throw RelayError("This Mac could not draw the code.") }
    let side = Int(image.extent.width)
    var bytes = [UInt8](repeating: 255, count: side * side)
    CIContext(options: [.workingColorSpace: NSNull()]).render(image, toBitmap: &bytes, rowBytes: side, bounds: image.extent, format: .R8, colorSpace: nil)
    return (0..<side).map { row in String(bytes[row * side ..< (row + 1) * side].map { $0 < 128 ? "1" : "0" }) }
}

func invite() async throws {
    let owner: Owner = try load("owner.json"), peer = randomHex(16), secret = randomHex(32), name = "iPhone-\(peer.prefix(4))", file = "hub-\(name).json"
    let until = Date.now.timeIntervalSince1970 + 600
    let phone = Phone(url: owner.url, space: owner.space, token: owner.token, peer: peer, key: randomHex(32), phone: true, until: until)
    try save(file, phone)
    // Whatever ends this before the phone has connected also ends the invitation.
    func end() async {
        let waits = (try? alone { let now: Phone? = try? load(file); if now?.until != nil { forget(file) }; return now?.until != nil }) ?? false
        // In a task of its own, because a canceled one sends nothing any more.
        if waits { await Task { _ = try? await relayCall("DELETE", "\(owner.url)/v1/spaces/\(owner.space)/peers/\(peer)", token: owner.token) }.value }
    }
    do {
        try await relayCall("POST", "\(owner.url)/v1/spaces/\(owner.space)/peers/\(peer)", token: owner.token, body: ["inviteHash": digest(secret)])
        struct Shown: Encodable { let name: String, qr: [String] }
        say(Shown(name: name, qr: try squares(RelayInvite(url: owner.url, space: owner.space, peer: peer, key: phone.key, invite: secret, node: name).text)))
        while Date.now.timeIntervalSince1970 < until, let now: Phone = try? load(file) {
            if now.until == nil { return say(["done": true]) }
            try await Task.sleep(for: .milliseconds(500))
        }
        throw RelayError("This code has expired. Show a new one.")
    } catch {
        await end()
        throw error
    }
}

func remove(_ name: String) async throws {
    guard isName(name), let phone = phones()[name] else { throw RelayError("There is no iPhone with that name.") }
    // With 401 the relay does not know this Mac any more, so the iPhone is out already.
    do { try await relayCall("DELETE", "\(phone.url)/v1/spaces/\(phone.space)/peers/\(phone.peer)", token: phone.token) }
    catch let error as RelayError where error.status == 401 {}
    forget("hub-\(name).json")
    say(["done": true])
}

/// The iPhones that are connected now, for the settings page. The file is old when nobody keeps it up.
actor Present {
    private var names: Set<String> = []
    let file: String
    init(_ board: String) { file = "\(board)/phones-on" }
    func set(_ name: String, _ here: Bool) { if here { names.insert(name) } else { names.remove(name) }; tell() }
    func tell() {
        struct State: Encodable { let at: Int, names: [String] }
        try? JSONEncoder().encode(State(at: Int(Date.now.timeIntervalSince1970), names: names.sorted())).write(to: URL(fileURLWithPath: file), options: .atomic)
    }
}

/// The phone switch of a board: a port that blood/phones.blood picks, and its code.
func openDoor(_ board: String) async throws -> NWConnection {
    struct Door: Decodable { let on: Bool, code: String }
    let door = try JSONDecoder().decode(Door.self, from: Data(contentsOf: URL(fileURLWithPath: "\(board)/phone.json")))
    guard door.on, let first = door.code.first, let at = Array("ABCDEFGHJKLMNPQRSTUVWXYZ23456789").firstIndex(of: first) else { throw RelayError("The phone switch is off.") }
    let connection = NWConnection(host: "127.0.0.1", port: .init(rawValue: UInt16(47264 + at % 16))!, using: .tcp)
    connection.start(queue: .global())
    try await connection.write(Data("\(door.code)\n".utf8))
    return connection
}

/// Keep one iPhone's way open. It is away most of the time, so waiting for it in vain is no failure.
func keep(_ name: String, _ phone: Phone, _ board: String, _ present: Present) async {
    var pause = 1.0, fresh = phone.until != nil
    while !Task.isCancelled {
        do {
            try await relayTalk(phone.pairing, .hub, patience: 55) {
                pause = 1; fresh = false
                let connection = try await openDoor(board)
                try alone {
                    guard var now: Phone = try? load("hub-\(name).json"), now.until != nil else { return }
                    now.until = nil
                    try save("hub-\(name).json", now, over: true)
                }
                await present.set(name, true)
                return connection
            }
        } catch let error as RelayError where error.status > 0 {
            // The relay says 401 before an iPhone has used its invitation, and after it was removed.
            pause = fresh ? 1 : min(30, pause * 2)
        } catch { pause = 1 }
        await present.set(name, false)
        try? await Task.sleep(for: .seconds(pause + .random(in: 0..<0.5)))
    }
}

func serve(_ board: String) async throws {
    let present = Present(board)
    var going: [String: (peer: String, task: Task<Void, Never>)] = [:]
    while true {
        let all = phones()
        for (name, one) in going where all[name]?.peer != one.peer { one.task.cancel(); going[name] = nil }
        for (name, phone) in all where going[name] == nil {
            // Left behind by an app that was stopped while it showed a code.
            if let until = phone.until, until < Date.now.timeIntervalSince1970 { forget("hub-\(name).json"); continue }
            going[name] = (phone.peer, Task { await keep(name, phone, board, present) })
        }
        await present.tell()
        try await Task.sleep(for: .seconds(2))
    }
}

@main struct Main {
    static func main() async {
        signal(SIGPIPE, SIG_IGN)
        let args = Array(CommandLine.arguments.dropFirst())
        let work = Task {
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
                try checkPrivate(folder.path)
                switch (args.first, args.count) {
                case ("login", 2): try await login(args[1])
                case ("invite", 1): try await invite()
                case ("remove", 2): try await remove(args[1])
                case ("serve", 2): try await serve(args[1])
                default: throw RelayError("Threadlane starts this program.")
                }
            } catch is CancellationError {} catch { say(["problem": error.localizedDescription]) }
        }
        // Threadlane closes the input when the person cancels, and the system does when Threadlane is gone.
        Thread.detachNewThread { while !FileHandle.standardInput.availableData.isEmpty {}; work.cancel() }
        await work.value
    }
}
