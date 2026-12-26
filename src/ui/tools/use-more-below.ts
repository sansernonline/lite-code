/** Whether part of a scrolling box is still out of sight below. */
import { useCallback, useEffect, useRef, useState } from "react";

export function useMoreBelow<T extends HTMLElement>() {
  const boxRef = useRef<T>(null);
  const [isMore, setIsMore] = useState(false);
  const onScroll = useCallback(() => {
    const box = boxRef.current;
    if (!box) return setIsMore(false);
    // The padding under the last line holds no text.
    const padding = parseFloat(getComputedStyle(box).paddingBottom) || 0;
    setIsMore(box.scrollHeight - box.scrollTop - box.clientHeight > padding + 2);
  }, []);
  useEffect(() => {
    onScroll();
    if (!boxRef.current) return;
    const resized = new ResizeObserver(onScroll);
    resized.observe(boxRef.current);
    return () => resized.disconnect();
  });
  return { boxRef, onScroll, isMore };
}

export const MORE_BELOW = "มีต่อด้านล่าง";
