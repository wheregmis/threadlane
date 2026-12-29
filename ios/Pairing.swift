// Pairs this phone with a Mac through a relay, and keeps the way there open while the app is in front.
import AVFoundation
import SafariServices
import UIKit
import VisionKit

@objc(PhoneRelay) @MainActor final class PhoneRelay: NSObject, @preconcurrency SFSafariViewControllerDelegate, DataScannerViewControllerDelegate {
    @objc static let shared = PhoneRelay()
    private var door: RelayDoor?
    private var waiting: Task<Void, Never>?

    // phone.blood reads from this file where to connect, and pairs with the Mac once it is there.
    private var file: URL { URL(fileURLWithPath: String(cString: getenv("THREADLANE_BLOOD_HOME"))).appendingPathComponent("relay") }

    /// iOS takes the port away from an app that sleeps, so this starts anew each time the app comes to the front.
    @objc func start() {
        stop()
        guard let pairing = Vault.load() else { return }
        let file = file
        var code = ""
        door = try? RelayDoor(pairing) { port in
            DispatchQueue.main.async { try? Data("{\"port\":\(port),\"code\":\"\(code)\"}".utf8).write(to: file, options: [.atomic, .completeFileProtection]) }
        }
        code = door?.code ?? ""
    }
    @objc func stop() {
        door?.close()
        door = nil
        try? FileManager.default.removeItem(at: file)
    }
    @objc func forget() { stop(); Vault.clear() }

    /// Read the code on the Mac with the camera. It is only read in here: another app could take a link with a scheme.
    @objc func scan(_ screen: UIViewController) {
        guard screen.presentedViewController == nil else { return }
        #if targetEnvironment(simulator)
        // The Simulator has no camera, so a test hands in the text. This is not in an app for an iPhone.
        if let text = ProcessInfo.processInfo.environment["THREADLANE_SCAN"] { return claim(text, screen) }
        #endif
        guard DataScannerViewController.isSupported else { return show(screen, "No camera", "This device cannot scan a code. Connect through a relay instead.") }
        AVCaptureDevice.requestAccess(for: .video) { allowed in
            Task { @MainActor in
                if allowed { self.openCamera(screen) } else { self.askForCamera(screen) }
            }
        }
    }
    private func openCamera(_ screen: UIViewController) {
        guard screen.presentedViewController == nil else { return }
        let camera = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])], isHighlightingEnabled: true)
        camera.delegate = self
        camera.title = "Scan the code on your Mac"
        camera.navigationItem.leftBarButtonItem = UIBarButtonItem(systemItem: .cancel, primaryAction: UIAction { _ in screen.dismiss(animated: true) })
        screen.present(UINavigationController(rootViewController: camera), animated: true) {
            do { try camera.startScanning() } catch { screen.dismiss(animated: true) { self.show(screen, "No camera", "The camera is not available now. Close other apps that use it and try again.") } }
        }
    }
    private func askForCamera(_ screen: UIViewController) {
        let box = UIAlertController(title: "Threadlane may not use the camera", message: "Allow it in Settings to scan the code on your Mac.", preferredStyle: .alert)
        box.addAction(UIAlertAction(title: "Cancel", style: .cancel))
        box.addAction(UIAlertAction(title: "Open Settings", style: .default) { _ in UIApplication.shared.open(URL(string: UIApplication.openSettingsURLString)!) })
        screen.present(box, animated: true)
    }
    func dataScanner(_ camera: DataScannerViewController, didAdd items: [RecognizedItem], allItems _: [RecognizedItem]) {
        guard case .barcode(let code)? = items.first, let text = code.payloadStringValue, camera.isScanning, let screen = camera.presentingViewController else { return }
        camera.stopScanning()
        screen.dismiss(animated: true) { self.claim(text, screen) }
    }
    func dataScanner(_ camera: DataScannerViewController, becameUnavailableWithError _: DataScannerViewController.ScanningUnavailable) {
        guard let screen = camera.presentingViewController else { return }
        screen.dismiss(animated: true) { self.show(screen, "No camera", "The camera is not available now. Try again.") }
    }
    private func claim(_ text: String, _ screen: UIViewController) {
        Task {
            do {
                try Vault.save(try await RelayInvite(text: text).claim())
                self.start()
            } catch { self.tell(screen, error) }
        }
    }

    @objc func pair(_ screen: UIViewController) {
        guard screen.presentedViewController == nil else { return }
        ask(screen, "Connect through your relay", "Type the address of your relay. Your Mac has to be signed in there already.", "https://relay.example.com", .URL, "Continue") { address in
            do { self.join(try RelayJoin(address: address), screen) } catch { self.tell(screen, error) }
        }
    }

    private func join(_ join: RelayJoin, _ screen: UIViewController) {
        let page = SFSafariViewController(url: join.link)
        page.delegate = self
        page.dismissButtonStyle = .cancel
        screen.present(page, animated: true)
        waiting = Task {
            do {
                let hub = try await join.approved()
                await withCheckedContinuation { done in screen.dismiss(animated: true) { done.resume() } }
                ask(screen, "Compare the code", "On your Mac, run “threadlane-relay devices” and type the code that it shows for \(join.name).", "ABCD-EFGH-JKMN-2345", .asciiCapable, "Compare") { typed in
                    Task {
                        do {
                            let pairing = try await Task.detached { try join.finish(hub, typed: typed) }.value
                            try Vault.save(pairing)
                            self.start()
                            self.show(screen, "The codes match", "Now run “threadlane-relay phone \(join.name)” on your Mac and leave it running.")
                        } catch { self.tell(screen, error) }
                    }
                }
            } catch is CancellationError {} catch { screen.dismiss(animated: true) { self.tell(screen, error) } }
        }
    }
    func safariViewControllerDidFinish(_: SFSafariViewController) { waiting?.cancel() }

    private func ask(_ screen: UIViewController, _ title: String, _ text: String, _ example: String, _ keys: UIKeyboardType, _ go: String, _ then: @escaping (String) -> Void) {
        let box = UIAlertController(title: title, message: text, preferredStyle: .alert)
        box.addTextField { field in
            field.placeholder = example
            field.accessibilityLabel = title
            field.keyboardType = keys
            field.autocorrectionType = .no
            field.autocapitalizationType = .none
        }
        box.addAction(UIAlertAction(title: "Cancel", style: .cancel))
        box.addAction(UIAlertAction(title: go, style: .default) { _ in then(box.textFields?.first?.text ?? "") })
        screen.present(box, animated: true)
    }
    private func tell(_ screen: UIViewController, _ error: Error) { show(screen, "Not connected", error.localizedDescription) }
    private func show(_ screen: UIViewController, _ title: String, _ text: String) {
        let box = UIAlertController(title: title, message: text, preferredStyle: .alert)
        box.addAction(UIAlertAction(title: "OK", style: .default))
        screen.present(box, animated: true)
    }
}

/// The pairing in the Keychain. It never leaves this phone, not in a backup either.
private enum Vault {
    private static let item: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: "dev.threadlane.phone.relay"]
    static func load() -> Pairing? {
        var found: CFTypeRef?
        guard SecItemCopyMatching(item.merging([kSecReturnData: true]) { $1 } as CFDictionary, &found) == errSecSuccess, let data = found as? Data else { return nil }
        return try? JSONDecoder().decode(Pairing.self, from: data)
    }
    static func save(_ pairing: Pairing) throws {
        clear()
        let new: [CFString: Any] = [kSecValueData: try JSONEncoder().encode(pairing), kSecAttrAccessible: kSecAttrAccessibleWhenUnlockedThisDeviceOnly]
        let status = SecItemAdd(item.merging(new) { $1 } as CFDictionary, nil)
        guard status == errSecSuccess else { throw RelayError("This phone could not keep the pairing (\(status)).") }
    }
    static func clear() { SecItemDelete(item as CFDictionary) }
}
