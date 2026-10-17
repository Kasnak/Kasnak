// SelfTest.swift: command-line check of KasZip.swift (macOS CI).
//   build.sh --selftest file.kas [more.kas …]
// Prints the entry, format and pixel size of each file's thumbnail; exits 1 on the first error.

import Foundation
import ImageIO

@main
struct SelfTest {
    static func main() {
        let files = CommandLine.arguments.dropFirst()
        guard !files.isEmpty else {
            print("usage: kasnak-ql-selftest file.kas …")
            exit(2)
        }
        for path in files {
            do {
                let t = try KasZip.thumbnail(at: URL(fileURLWithPath: path))
                guard let source = CGImageSourceCreateWithData(t.data as CFData, nil),
                      let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
                else { throw KasZipError.badImage }
                print("\(path): \(t.entry) \(t.isPNG ? "PNG" : "JPEG") \(image.width)x\(image.height)")
            } catch {
                print("\(path): ERROR \(error)")
                exit(1)
            }
        }
    }
}
