'use client';

import { useEffect, useRef, useState, type RefObject } from 'react';
import type { BlockTime, Task, TimeBlock } from '@/types';
import { fixedTime, localDate, looseTime } from '@/lib/calendar';
import { draggedEnd, draggedTime, selectedTime, snapFor, snapForEnd, type LineEnd, type Scale } from '@/lib/timeline';

/** What the pointer is dragging. */
export type Drag =
  /** A task from the list. */
  | { kind: 'new'; taskId: string }
  | { kind: 'move' | 'resize'; block: TimeBlock }
  /** An end of a task's line. The new time is then a moment or, for a whole day, a loose time. */
  | { kind: LineEnd; task: Task }
  /** Free time, on the line of a task or on none. `worked` if it is where worked time is shown. */
  | { kind: 'select'; taskId?: string; worked?: boolean };

interface Pointer {
  drag: Drag;
  fromX: number;
  fromY: number;
}

// Less than this is a click.
const DRAG_DISTANCE = 4;

/**
 * Dragging on the diagram whose time axis is `axisRef`. `preview` is the time that letting go now
 * would set; then `onDrop` gets it.
 */
export function useTimeDrag(axisRef: RefObject<HTMLElement | null>, scale: Scale, onDrop: (drag: Drag, time: BlockTime) => void) {
  const [preview, setPreview] = useState<{ drag: Drag; time: BlockTime } | null>(null);
  // The listeners below live as long as a drag, and the diagram may change meanwhile.
  const latest = useRef({ scale, onDrop });
  useEffect(() => {
    latest.current = { scale, onDrop };
  });
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);

  const start = (event: React.PointerEvent, drag: Drag) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    stop.current?.();
    const pointer: Pointer = { drag, fromX: event.clientX, fromY: event.clientY };
    let moved = false;

    const timeAt = (e: PointerEvent): BlockTime | null => {
      const axis = axisRef.current?.getBoundingClientRect();
      if (!axis) return null;
      const outside = e.clientX < axis.left || e.clientX > axis.right || e.clientY < axis.top || e.clientY > axis.bottom;
      if (drag.kind === 'new' && outside) return null;
      const x = (clientX: number) => (clientX - axis.left) / axis.width;
      const step = 'task' in drag
        ? snapForEnd(latest.current.scale, drag.task, drag.kind, axis.width)
        : snapFor(latest.current.scale, axis.width);
      // Holding Shift sets the time to the minute.
      const snap = step !== null && e.shiftKey ? 1 : step;
      if ('task' in drag) {
        const { scale } = latest.current;
        const { date, time } = draggedEnd(scale, drag.task, drag.kind, x(pointer.fromX), x(e.clientX), snap);
        const moment = localDate(date, time);
        return time ? fixedTime(moment, moment) : looseTime(moment);
      }
      if (drag.kind === 'select') return selectedTime(latest.current.scale, x(pointer.fromX), x(e.clientX), snap);
      const what = drag.kind === 'new' ? { kind: drag.kind } : { kind: drag.kind, time: drag.block.time };
      return draggedTime(latest.current.scale, what, x(pointer.fromX), x(e.clientX), snap);
    };
    const onMove = (e: PointerEvent) => {
      if (!moved && Math.hypot(e.clientX - pointer.fromX, e.clientY - pointer.fromY) < DRAG_DISTANCE) return;
      moved = true;
      e.preventDefault();
      const time = timeAt(e);
      setPreview(time && { drag, time });
    };
    const onUp = (e: PointerEvent) => {
      end();
      if (!moved) return;
      // The browser reports a click after this, which would open what was dragged.
      const ignore = (click: MouseEvent) => {
        click.stopPropagation();
        click.preventDefault();
      };
      window.addEventListener('click', ignore, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', ignore, { capture: true }));
      const time = timeAt(e);
      if (time) latest.current.onDrop(drag, time);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') end();
    };
    const end = () => {
      stop.current = null;
      setPreview(null);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', end);
      window.removeEventListener('keydown', onKey);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', end);
    window.addEventListener('keydown', onKey);
    stop.current = end;
  };

  return { preview, start };
}
