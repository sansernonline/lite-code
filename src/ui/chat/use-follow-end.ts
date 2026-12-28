/** Keeps the end of a scrolling box in view until the user scrolls up to read. */
import { useCallback, useEffect, useRef, type RefObject } from "react";

const FOLLOW_PX = 120;

/** `isShown`: the box is on the page. `follow` goes to the end unless the user has left it. */
export function useFollowEnd(box: RefObject<HTMLElement | null>, isShown: boolean) {
  const isFollowing = useRef(true);
  const follow = useCallback(() => {
    if (isFollowing.current) box.current?.scrollTo({ top: box.current.scrollHeight });
  }, [box]);

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    let lastTop = element.scrollTop;
    // Content that grows also leaves the end behind; only a move up is the user's.
    const onScroll = () => {
      const { scrollHeight, scrollTop, clientHeight } = element;
      if (scrollHeight - scrollTop - clientHeight < FOLLOW_PX) isFollowing.current = true;
      else if (scrollTop < lastTop) isFollowing.current = false;
      lastTop = scrollTop;
    };
    element.addEventListener("scroll", onScroll);
    // A notice above the composer makes the box shorter.
    const resized = new ResizeObserver(follow);
    resized.observe(element);
    return () => {
      element.removeEventListener("scroll", onScroll);
      resized.disconnect();
    };
  }, [box, follow, isShown]);

  const toEnd = useCallback(() => {
    isFollowing.current = true;
    follow();
  }, [follow]);
  return { follow, toEnd };
}
