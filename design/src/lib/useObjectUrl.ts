import { useEffect, useState } from "react";

/** An address for a picture that is only in memory, given back when it changes or goes away. */
export function useObjectUrl(blob?: Blob): string | undefined {
  const [made, setMade] = useState<{ blob: Blob; url: string }>();
  useEffect(() => {
    if (!blob) return;
    const url = URL.createObjectURL(blob);
    setMade({ blob, url });
    return () => URL.revokeObjectURL(url);
  }, [blob]);
  return made && made.blob === blob ? made.url : undefined;
}
