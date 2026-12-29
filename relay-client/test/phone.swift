// Runs ios/Relay.swift for phone.test.mjs and relay/test/mac.test.mjs.
import CoreImage
import Foundation

@main struct Main {
    static func main() async throws {
        setvbuf(stdout, nil, _IOLBF, 0)
        let args = CommandLine.arguments
        if args[1] == "code" { return print(try compareCode(space: args[2], peer: args[3], hub: args[4], phone: args[5])) }
        if args[1] == "read" {
            // What a camera would read from the squares, drawn as large as the window draws them.
            let rows = try JSONDecoder().decode([String].self, from: Data(args[2].utf8)), side = rows.count + 8
            var dots = [UInt8](repeating: 255, count: side * side)
            for (y, row) in rows.enumerated() { for (x, dot) in row.enumerated() where dot == "1" { dots[(y + 4) * side + x + 4] = 0 } }
            let image = CIImage(bitmapData: Data(dots), bytesPerRow: side, size: CGSize(width: side, height: side), format: .L8, colorSpace: CGColorSpaceCreateDeviceGray())
            let reader = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: [CIDetectorAccuracy: CIDetectorAccuracyHigh])!
            return print((reader.features(in: image.samplingNearest().transformed(by: .init(scaleX: 4, y: 4))).first as? CIQRCodeFeature)?.messageString ?? "nothing")
        }
        if args[1] == "claim" {
            do { print(String(decoding: try JSONEncoder().encode(try await RelayInvite(text: args[2]).claim()), as: UTF8.self)) } catch { print(error.localizedDescription) }
            return
        }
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
