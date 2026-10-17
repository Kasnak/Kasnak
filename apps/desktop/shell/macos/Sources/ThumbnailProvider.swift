// ThumbnailProvider.swift: Quick Look thumbnail extension for Kasnak `.kas` files
// (PLAN.md D-35). Finder, Quick Look and the Dock ask it for thumbnails of files whose type is
// `org.kasnak.kas` (declared by the app's Info.plist via tauri.conf.json fileAssociations).
//
// UNVERIFIED: written on Windows; it has not been compiled or run yet (see docs/desktop.md).

import CoreGraphics
import Foundation
import ImageIO
import QuickLookThumbnailing

@objc(KasnakThumbnailProvider)
final class ThumbnailProvider: QLThumbnailProvider {
    override func provideThumbnail(
        for request: QLFileThumbnailRequest,
        _ handler: @escaping (QLThumbnailReply?, Error?) -> Void
    ) {
        do {
            let thumbnail = try KasZip.thumbnail(at: request.fileURL)
            let options = [kCGImageSourceShouldCache: false] as CFDictionary
            guard let source = CGImageSourceCreateWithData(thumbnail.data as CFData, options),
                  let image = CGImageSourceCreateImageAtIndex(source, 0, options),
                  image.width > 0, image.height > 0, image.width <= 16_384, image.height <= 16_384
            else {
                throw KasZipError.badImage
            }
            let size = KasZip.fit(width: image.width, height: image.height, into: request.maximumSize)
            let reply = QLThumbnailReply(contextSize: size, drawing: { context -> Bool in
                // JPEG thumbnails are opaque; PNG previews keep their transparency.
                context.interpolationQuality = .high
                context.draw(image, in: CGRect(origin: .zero, size: size))
                return true
            })
            handler(reply, nil)
        } catch {
            handler(nil, error)
        }
    }
}
