// Runs ios/Relay.swift for phone.test.mjs.
import Foundation

@main struct Main {
    static func main() async throws {
        setvbuf(stdout, nil, _IOLBF, 0)
        let args = CommandLine.arguments
        if args[1] == "code" { return print(try compareCode(space: args[2], peer: args[3], hub: args[4], phone: args[5])) }
        if args[1] == "join" {
            do {
                let join = try RelayJoin(address: args[2])
                print(join.link)
                let pairing = try join.finish(try await join.approved(), typed: readLine() ?? "")
                print(String(decoding: try JSONEncoder().encode(pairing), as: UTF8.self))
            } catch { print(error.localizedDescription) }
            return
        }
        let pairing = try JSONDecoder().decode(Pairing.self, from: Data(args[2].utf8))
        let said = AsyncStream.makeStream(of: UInt16.self)
        let door = try RelayDoor(pairing) { said.continuation.yield($0) }
        for await port in said.stream { print("\(port) \(door.code)") }
    }
}
