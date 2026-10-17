// KasZip.swift: reads the thumbnail image from a Kasnak `.kas` file (a zip archive).
//
// Same rules as the Windows provider (apps/desktop/shell/windows/src/kaszip.rs):
// `thumbnail.jpg` (512×512 JPEG, current files) is preferred, `preview.png` (256×256 PNG,
// older files) is the fallback. Only the end-of-central-directory record, the central
// directory, one local header and one entry are read; every offset and size is
// bounds-checked; zip64, multi-disk and encrypted archives are refused; entries may be stored
// or deflated (raw DEFLATE via the Compression framework). Files come from the internet and
// Quick Look parses them without asking, so nothing here may trap on bad input.
//
// UNVERIFIED: written on Windows; it has not been compiled yet (see docs/desktop.md).

import Compression
import CoreGraphics
import Foundation

enum KasZipError: Error {
    case malformed(String)
    case unsupported(String)
    case tooLarge
    case notFound
    case badImage
}

struct KasThumbnailImage {
    let data: Data
    let isPNG: Bool
    let entry: String
}

enum KasZip {
    static let thumbnailEntry = "thumbnail.jpg"
    static let previewEntry = "preview.png"
    static let maxCentralDirectory = 4 << 20
    static let maxImage = 32 << 20
    static let maxFileSize: UInt64 = 0xFFFF_FFFF  // no zip64

    private static let eocdSignature: UInt32 = 0x0605_4b50
    private static let centralSignature: UInt32 = 0x0201_4b50
    private static let localSignature: UInt32 = 0x0403_4b50

    /// Thumbnail of the `.kas` file at `url`. The file is memory-mapped, so only the pages that
    /// are actually read (directory and image) are loaded.
    static func thumbnail(at url: URL) throws -> KasThumbnailImage {
        let size = try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
        guard size >= 22, UInt64(size) <= maxFileSize else { throw KasZipError.malformed("size") }
        let data = try Data(contentsOf: url, options: .alwaysMapped)
        return try thumbnail(in: data)
    }

    /// Thumbnail of `.kas` bytes.
    static func thumbnail(in data: Data) throws -> KasThumbnailImage {
        let bytes = Bytes(data)
        let (eocd, total, cdSize, cdOffset) = try findEndOfCentralDirectory(bytes)
        guard cdSize <= maxCentralDirectory else { throw KasZipError.tooLarge }
        guard cdOffset + cdSize <= eocd else { throw KasZipError.malformed("central directory range") }

        struct Entry { let method: Int; let compressed: Int; let uncompressed: Int; let localOffset: Int }
        var thumbnail: Entry?
        var preview: Entry?
        var pos = cdOffset
        for _ in 0..<total {
            guard try bytes.u32(pos) == centralSignature else { throw KasZipError.malformed("central entry") }
            let flags = try bytes.u16(pos + 8)
            let entry = try Entry(
                method: bytes.u16(pos + 10),
                compressed: bytes.u32int(pos + 20),
                uncompressed: bytes.u32int(pos + 24),
                localOffset: bytes.u32int(pos + 42)
            )
            let nameLength = try bytes.u16(pos + 28)
            let extraLength = try bytes.u16(pos + 30)
            let commentLength = try bytes.u16(pos + 32)
            let nameStart = pos + 46
            guard nameStart + nameLength <= cdOffset + cdSize else { throw KasZipError.malformed("entry name") }
            let name = try bytes.slice(nameStart, nameLength)
            let encrypted = flags & 1 != 0
            if !encrypted && name == Data(thumbnailEntry.utf8) {
                thumbnail = entry
            } else if !encrypted && name == Data(previewEntry.utf8) {
                preview = entry
            }
            pos = nameStart + nameLength + extraLength + commentLength
        }

        var lastError: Error = KasZipError.notFound
        for (name, candidate) in [(thumbnailEntry, thumbnail), (previewEntry, preview)] {
            guard let e = candidate else { continue }
            do {
                guard e.compressed <= maxImage, e.uncompressed <= maxImage else { throw KasZipError.tooLarge }
                guard e.localOffset + 30 <= cdOffset,
                      try bytes.u32(e.localOffset) == localSignature
                else { throw KasZipError.malformed("local header") }
                let localNameLength = try bytes.u16(e.localOffset + 26)
                let localExtraLength = try bytes.u16(e.localOffset + 28)
                let dataStart = e.localOffset + 30 + localNameLength + localExtraLength
                guard dataStart + e.compressed <= cdOffset else { throw KasZipError.malformed("entry data range") }
                let raw = try bytes.slice(dataStart, e.compressed)
                let image: Data
                switch e.method {
                case 0:
                    guard e.compressed == e.uncompressed else { throw KasZipError.malformed("stored size") }
                    image = raw
                case 8:
                    image = try inflate(raw, expected: e.uncompressed)
                default:
                    throw KasZipError.unsupported("compression method \(e.method)")
                }
                if let isPNG = sniff(image) {
                    return KasThumbnailImage(data: image, isPNG: isPNG, entry: name)
                }
                throw KasZipError.badImage
            } catch {
                lastError = error
            }
        }
        throw lastError
    }

    /// (EOCD offset, entry count, central directory size, central directory offset).
    private static func findEndOfCentralDirectory(_ b: Bytes) throws -> (Int, Int, Int, Int) {
        guard b.count >= 22 else { throw KasZipError.malformed("too small") }
        let tailStart = max(0, b.count - (22 + 0xFFFF))
        var i = b.count - 22
        while i >= tailStart {
            if try b.u32(i) == eocdSignature, try i + 22 + b.u16(i + 20) == b.count {
                let disk = try b.u16(i + 4)
                let cdDisk = try b.u16(i + 6)
                let onDisk = try b.u16(i + 8)
                let total = try b.u16(i + 10)
                let cdSize = try b.u32(i + 12)
                let cdOffset = try b.u32(i + 16)
                if total == 0xFFFF || cdSize == 0xFFFF_FFFF || cdOffset == 0xFFFF_FFFF {
                    throw KasZipError.unsupported("zip64")
                }
                guard disk == 0, cdDisk == 0, onDisk == total else { throw KasZipError.unsupported("multi-disk") }
                return (i, total, Int(cdSize), Int(cdOffset))
            }
            i -= 1
        }
        throw KasZipError.malformed("no end of central directory")
    }

    /// Raw DEFLATE (zip method 8) with an exact expected size.
    private static func inflate(_ input: Data, expected: Int) throws -> Data {
        guard expected > 0, !input.isEmpty else { throw KasZipError.malformed("empty deflate entry") }
        var output = Data(count: expected)
        let written = output.withUnsafeMutableBytes { (dst: UnsafeMutableRawBufferPointer) -> Int in
            input.withUnsafeBytes { (src: UnsafeRawBufferPointer) -> Int in
                guard let d = dst.bindMemory(to: UInt8.self).baseAddress,
                      let s = src.bindMemory(to: UInt8.self).baseAddress
                else { return 0 }
                return compression_decode_buffer(d, expected, s, input.count, nil, COMPRESSION_ZLIB)
            }
        }
        guard written == expected else { throw KasZipError.malformed("bad deflate data") }
        return output
    }

    /// true = PNG, false = JPEG, nil = neither.
    static func sniff(_ d: Data) -> Bool? {
        let head = [UInt8](d.prefix(8))
        if head.count >= 3 && head[0] == 0xFF && head[1] == 0xD8 && head[2] == 0xFF { return false }
        if head == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] { return true }
        return nil
    }

    /// Size that fits `maxSize` keeping the aspect ratio (at least 1×1).
    static func fit(width: Int, height: Int, into maxSize: CGSize) -> CGSize {
        guard width > 0, height > 0, maxSize.width > 0, maxSize.height > 0 else { return CGSize(width: 1, height: 1) }
        let w = CGFloat(width)
        let h = CGFloat(height)
        let scale = min(maxSize.width / w, maxSize.height / h)
        return CGSize(width: max(1, (w * scale).rounded()), height: max(1, (h * scale).rounded()))
    }
}

/// Bounds-checked little-endian access to `Data` (independent of the slice's startIndex).
private struct Bytes {
    let data: Data
    let base: Int
    let count: Int

    init(_ data: Data) {
        self.data = data
        base = data.startIndex
        count = data.count
    }

    func u16(_ i: Int) throws -> Int {
        guard i >= 0, i + 2 <= count else { throw KasZipError.malformed("truncated") }
        return Int(data[base + i]) | Int(data[base + i + 1]) << 8
    }

    func u32(_ i: Int) throws -> UInt32 {
        guard i >= 0, i + 4 <= count else { throw KasZipError.malformed("truncated") }
        let b0 = UInt32(data[base + i])
        let b1 = UInt32(data[base + i + 1]) << 8
        let b2 = UInt32(data[base + i + 2]) << 16
        let b3 = UInt32(data[base + i + 3]) << 24
        return b0 | b1 | b2 | b3
    }

    func u32int(_ i: Int) throws -> Int {
        Int(try u32(i))
    }

    func slice(_ start: Int, _ length: Int) throws -> Data {
        guard start >= 0, length >= 0, start + length <= count else { throw KasZipError.malformed("truncated") }
        return data.subdata(in: (base + start)..<(base + start + length))
    }
}
