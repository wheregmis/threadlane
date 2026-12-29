// The phone's end of the relay: the "peer" of relay-client/channel.mjs, and what relay-client/login.mjs does for a device
// that joins. relay-client/test/phone.test.mjs runs it against both. Pairing.swift is the part that needs an iPhone.
import CommonCrypto
import CryptoKit
import Foundation
import Network

struct RelayError: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

/// What a paired phone keeps. The relay never sees `key`.
struct Pairing: Codable, Equatable { var url, space, peer, key, token: String }

typealias AgreementKey = Curve25519.KeyAgreement.PrivateKey

// An X25519 public key in SPKI form is this and the 32 bytes of the key.
private let spki = Data([0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00])
private func der(_ key: AgreementKey) -> Data { spki + key.publicKey.rawRepresentation }
private func agree(_ key: AgreementKey, _ other: Data) throws -> SharedSecret {
    guard other.count == 44, other.prefix(12) == spki else { throw RelayError("The relay sent an invalid key.") }
    return try key.sharedSecretFromKeyAgreement(with: .init(rawRepresentation: Data(other.suffix(32))))
}

func hex(_ data: some Sequence<UInt8>) -> String { data.map { String(format: "%02x", $0) }.joined() }
func unhex(_ text: String) -> Data? {
    guard text.count % 2 == 0, text.allSatisfy({ "0123456789abcdef".contains($0) }) else { return nil }
    return Data(stride(from: 0, to: text.count, by: 2).compactMap { UInt8(text.dropFirst($0).prefix(2), radix: 16) })
}
func randomHex(_ bytes: Int) -> String { hex((0..<bytes).map { _ in UInt8.random(in: 0...255) }) }
func base64url(_ data: Data) -> String {
    data.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
}
func unbase64url(_ text: String) -> Data? {
    let plain = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
    return Data(base64Encoded: plain + String(repeating: "=", count: (4 - plain.count % 4) % 4))
}

// MARK: Pairing, as in login.mjs

private let label = "threadlane-relay-login-v1"
private let letters = Array("ABCDEFGHJKLMNPQRSTUVWXYZ23456789")

func sharedKey(_ key: AgreementKey, hub: String, space: String, peer: String) throws -> String {
    let shared = try agree(key, unbase64url(hub) ?? Data())
    return shared.hkdfDerivedSymmetricKey(using: SHA256.self, salt: Data(), sharedInfo: Data("\(label)/\(space)/\(peer)".utf8), outputByteCount: 32)
        .withUnsafeBytes { hex($0) }
}

func compareCode(space: String, peer: String, hub: String, phone: String) throws -> String {
    let secret = "\(space)/\(peer)/\(hub)/\(phone)"
    var bytes = [UInt8](repeating: 0, count: 10)
    guard CCKeyDerivationPBKDF(CCPBKDFAlgorithm(kCCPBKDF2), secret, secret.utf8.count, label, label.utf8.count,
                               CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA256), 600_000, &bytes, bytes.count) == kCCSuccess else { throw RelayError("This phone could not make the code.") }
    var code = "", bits = 0, count = 0
    for byte in bytes {
        bits = bits << 8 | Int(byte); count += 8
        while count >= 5 { count -= 5; code.append(letters[bits >> count & 31]) }
    }
    return code
}

private func plain(_ code: String) -> String { code.uppercased().filter { !$0.isWhitespace && $0 != "-" } }

/// One try to join. Nothing of it is kept before the person has compared the code.
struct RelayJoin {
    struct Hub: Codable { let space, name, pub: String }
    let url: String, name: String
    let peer: String, token = randomHex(32), key = AgreementKey()

    init(address: String) throws {
        let text = address.trimmingCharacters(in: .whitespaces)
        guard let u = URLComponents(string: text.contains("://") ? text : "https://\(text)"), let host = u.host, !host.isEmpty,
              ["", "/"].contains(u.path), u.query == nil, u.fragment == nil, u.user == nil, u.password == nil,
              u.scheme == "https" || u.scheme == "http" && ["127.0.0.1", "localhost"].contains(host)
        else { throw RelayError("Type the address of your relay, such as https://relay.example.com.") }
        url = "\(u.scheme!)://\(host)\(u.port.map { ":\($0)" } ?? "")"
        peer = randomHex(16)
        // Two phones must not share a name on the Mac.
        name = "iPhone-\(peer.prefix(4))"
    }

    var phone: String { base64url(der(key)) }

    /// The page where the person signs in and approves this phone. Everything in it is public.
    var link: URL {
        let ask = ["role": "peer", "id": peer, "name": name, "pub": phone, "hash": hex(SHA256.hash(data: Data(token.utf8)))]
        return URL(string: "\(url)/login?r=\(base64url(try! JSONEncoder().encode(ask)))")!
    }

    /// Ask until somebody approved this phone. Every other answer means that it did not happen yet.
    func approved() async throws -> Hub {
        var request = URLRequest(url: URL(string: "\(url)/v1/logins/\(peer)")!, timeoutInterval: 10)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let until = Date.now + 600
        while Date.now < until {
            if let (data, response) = try? await relaySession.data(for: request), (response as? HTTPURLResponse)?.statusCode == 200 {
                let hub = try JSONDecoder().decode(Hub.self, from: data)
                guard unhex(hub.space)?.count == 16, unbase64url(hub.pub)?.count == 44 else { throw RelayError("The relay sent an invalid answer.") }
                return hub
            }
            try await Task.sleep(for: .seconds(2))
        }
        throw RelayError("Nobody approved this phone within ten minutes. Start again.")
    }

    /// The relay passed on both public keys. Only the same code on both sides shows that it did not change them.
    func finish(_ hub: Hub, typed: String) throws -> Pairing {
        guard plain(typed) == (try compareCode(space: hub.space, peer: peer, hub: hub.pub, phone: phone)) else {
            throw RelayError("The codes differ, so nothing was set up. On your Mac, run “threadlane-relay revoke \(name)” and start again.")
        }
        return Pairing(url: url, space: hub.space, peer: peer, key: try sharedKey(key, hub: hub.pub, space: hub.space, peer: peer), token: token)
    }
}

// MARK: The encrypted channel, as in channel.mjs

let relayFrame = 65536

/// One direction. A frame that was changed, dropped, repeated or reordered does not open, and the session ends.
struct RelayStream {
    let key: SymmetricKey
    var count: UInt64 = 0
    private mutating func nonce() throws -> AES.GCM.Nonce {
        defer { count += 1 }
        return try AES.GCM.Nonce(data: Data(count: 4) + withUnsafeBytes(of: count.bigEndian) { Data($0) })
    }
    mutating func seal(_ data: Data) throws -> Data {
        let box = try AES.GCM.seal(data, using: key, nonce: nonce())
        return box.ciphertext + box.tag
    }
    mutating func open(_ frame: Data) throws -> Data {
        guard frame.count >= 16, frame.count <= relayFrame else { throw RelayError("Invalid encrypted frame") }
        return try AES.GCM.open(.init(nonce: nonce(), ciphertext: frame.dropLast(16), tag: frame.suffix(16)), using: key)
    }
}

struct RelayHello {
    let key = AgreementKey()
    let bytes: Data
    init() { bytes = Data([2]) + Data((0..<32).map { _ in UInt8.random(in: 0...255) }) + der(key) }

    func accept(_ hub: Data, _ pairing: Pairing) throws -> (send: RelayStream, receive: RelayStream) {
        guard hub.count == 77, hub.first == 1, let secret = unhex(pairing.key), secret.count == 32 else { throw RelayError("Invalid peer challenge") }
        let shared = try agree(key, Data(hub.suffix(44))).withUnsafeBytes { Data($0) }
        func derive(_ from: String) -> RelayStream {
            RelayStream(key: HKDF<SHA256>.deriveKey(inputKeyMaterial: SymmetricKey(data: shared + secret), salt: hub + bytes,
                                                    info: Data("threadlane-relay-v1/\(pairing.space)/\(pairing.peer)/\(from)".utf8), outputByteCount: 32))
        }
        return (derive("peer"), derive("hub"))
    }
}

/// A redirect would carry the phone's token to another place.
private final class NoRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(_: URLSession, task _: URLSessionTask, willPerformHTTPRedirection _: HTTPURLResponse, newRequest _: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}
private let relaySession = URLSession(configuration: .ephemeral, delegate: NoRedirects(), delegateQueue: nil)

private extension NWConnection {
    /// What has arrived, or nil at the end.
    func read(_ most: Int) async throws -> Data? {
        try await withCheckedThrowingContinuation { next in
            receive(minimumIncompleteLength: 1, maximumLength: most) { data, _, _, error in
                if let error { next.resume(throwing: error) } else { next.resume(returning: data) }
            }
        }
    }
    func write(_ data: Data) async throws {
        try await withCheckedThrowingContinuation { (next: CheckedContinuation<Void, Error>) in
            send(content: data, completion: .contentProcessed { error in if let error { next.resume(throwing: error) } else { next.resume() } })
        }
    }
}

private extension URLSessionWebSocketTask {
    func frame() async throws -> Data {
        guard case .data(let data) = try await receive() else { throw RelayError("Expected binary data") }
        return data
    }
}

/// Where phone.blood connects inside the app. Each connection is one session through the relay to the Mac.
/// Other apps can reach this port too, so phone.blood says a code first that only this app knows.
final class RelayDoor: @unchecked Sendable {
    let code = randomHex(16)
    private let pairing: Pairing
    private let listener: NWListener
    private let queue = DispatchQueue(label: "relay")
    private var session: Task<Void, Never>?

    init(_ pairing: Pairing, ready: @escaping @Sendable (UInt16) -> Void) throws {
        self.pairing = pairing
        let here = NWParameters.tcp
        here.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: here)
        listener.stateUpdateHandler = { [listener] state in if case .ready = state, let port = listener.port { ready(port.rawValue) } }
        listener.newConnectionHandler = { [weak self] connection in
            guard let self else { return connection.cancel() }
            connection.start(queue: self.queue)
            Task { await self.greet(connection) }
        }
        listener.start(queue: queue)
    }

    func close() { queue.async { self.listener.cancel(); self.session?.cancel() } }

    private func greet(_ connection: NWConnection) async {
        let line = Data("\(code)\n".utf8)
        var said = Data()
        while said.count < line.count, let more = try? await connection.read(line.count - said.count) { said += more }
        // Comparing digests takes the same time for every wrong code.
        guard SHA256.hash(data: said) == SHA256.hash(data: line) else { return connection.cancel() }
        queue.async {
            // The relay takes one connection of a phone at a time.
            self.session?.cancel()
            self.session = Task { await self.run(connection) }
        }
    }

    private func run(_ connection: NWConnection) async {
        var request = URLRequest(url: URL(string: "ws\(pairing.url.dropFirst(4))/v1/spaces/\(pairing.space)/peers/\(pairing.peer)/ws?role=peer")!)
        request.setValue("Bearer \(pairing.token)", forHTTPHeaderField: "Authorization")
        let socket = relaySession.webSocketTask(with: request)
        socket.maximumMessageSize = relayFrame
        socket.resume()
        await withTaskCancellationHandler {
            // No answer within this time ends it. phone.blood then tries again.
            let late = Task { try await Task.sleep(for: .seconds(20)); socket.cancel() }
            defer { late.cancel(); socket.cancel(with: .normalClosure, reason: nil); connection.cancel() }
            guard let (send, receive) = try? await self.meet(socket) else { return }
            late.cancel()
            await withTaskGroup(of: Void.self) { group in
                group.addTask { try? await Self.up(connection, socket, send) }
                group.addTask { try? await Self.down(socket, connection, receive) }
                group.addTask { try? await Self.heart(socket) }
                // One that ends takes the others with it.
                await group.next()
                socket.cancel(); connection.cancel(); group.cancelAll()
            }
        } onCancel: { socket.cancel(); connection.cancel() }
    }

    /// Both sides prove that they have the key before anything of the board is sent.
    private func meet(_ socket: URLSessionWebSocketTask) async throws -> (RelayStream, RelayStream) {
        guard case .string("{\"type\":\"ready\"}") = try await socket.receive() else { throw RelayError("Invalid relay readiness") }
        let hello = RelayHello()
        try await socket.send(.data(hello.bytes))
        var (send, receive) = try hello.accept(try await socket.frame(), pairing)
        try await socket.send(.data(send.seal(Data())))
        guard try receive.open(try await socket.frame()).isEmpty else { throw RelayError("Peer authentication failed") }
        return (send, receive)
    }

    private static func up(_ connection: NWConnection, _ socket: URLSessionWebSocketTask, _ stream: RelayStream) async throws {
        var stream = stream
        while let data = try await connection.read(relayFrame - 16) { try await socket.send(.data(stream.seal(data))) }
    }
    private static func down(_ socket: URLSessionWebSocketTask, _ connection: NWConnection, _ stream: RelayStream) async throws {
        var stream = stream
        while true {
            let data = try stream.open(try await socket.frame())
            if data.isEmpty { throw RelayError("Empty relay data") }
            try await connection.write(data)
        }
    }
    private static func heart(_ socket: URLSessionWebSocketTask) async throws {
        while true {
            try await Task.sleep(for: .seconds(15))
            // 45 seconds without an answer end the session, as on the Mac.
            let late = Task { try await Task.sleep(for: .seconds(30)); socket.cancel() }
            defer { late.cancel() }
            try await withCheckedThrowingContinuation { (next: CheckedContinuation<Void, Error>) in
                socket.sendPing { error in if let error { next.resume(throwing: error) } else { next.resume() } }
            }
        }
    }
}
