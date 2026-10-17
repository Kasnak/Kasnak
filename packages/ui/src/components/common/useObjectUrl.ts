import { useEffect, useState } from 'react';

/**
 * A blob URL for `bytes`, revoked when the bytes change or the component unmounts. Created in
 * an effect (not a memo) so React StrictMode's mount → cleanup → mount cycle can't leave the
 * component holding an already revoked URL.
 */
export function useObjectUrl(bytes: Uint8Array | null | undefined, type: string): string | null {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!bytes || typeof URL.createObjectURL !== 'function') {
      setUrl(null);
      return;
    }
    const u = URL.createObjectURL(new Blob([bytes as BlobPart], { type }));
    setUrl(u);
    return () => URL.revokeObjectURL(u);
  }, [bytes, type]);
  return url;
}
