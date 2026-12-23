'use client';

import React, { useEffect, useMemo, useState } from 'react';
import FullCalendar, { useCalendarController, type EventApi, type EventInput } from '@fullcalendar/react';
import dayGridPlugin from '@fullcalendar/react/daygrid';
import interactionPlugin from '@fullcalendar/react/interaction';
import classicTheme from '@fullcalendar/react/themes/classic';
import timeGridPlugin from '@fullcalendar/react/timegrid';
import '@fullcalendar/react/skeleton.css';
import '@fullcalendar/react/themes/classic/theme.css';
import '@fullcalendar/react/themes/classic/palette.css';
import { ChevronLeft, ChevronRight, Plus, SlidersHorizontal } from 'lucide-react';
import type { BlockTime, Task, TimeBlock } from '@/types';
import { doneColumnId } from '@/lib/board';
import { backdropAt, dayPartNames, dayPartOrder, entryKey, fixedTime, hoursText, isBackdrop, looseTime, plannedHours } from '@/lib/calendar';
import { useCalendar } from '@/store/useCalendar';
import { usePlanning } from '@/store/usePlanning';
import { useStore } from '@/store/useStore';
import { BlockModal } from './BlockModal';
import { CalendarTasks } from './CalendarTasks';
import { Modal, primaryButtonClass, secondaryButtonClass } from './Modal';
import { PlanningSettingsModal } from './PlanningSettingsModal';

interface CalendarViewProps {
  /** The tasks to plan, finished ones included. */
  tasks: Task[];
  onOpenTask: (task: Task) => void;
}

const HOUR = 60 * 60 * 1000;

const views = {
  timeGridDay: 'Day',
  threeDays: '3 days',
  workWeek: 'Work week',
  timeGridWeek: 'Week',
  dayGridMonth: 'Month',
} as const;
type View = keyof typeof views;

// The view is a preference of this device.
const VIEW_KEY = 'tohdohboard-calendar-view';

function readView(): View {
  try {
    const stored = localStorage.getItem(VIEW_KEY);
    if (stored && stored in views) return stored as View;
  } catch {
    // Storage unavailable (e.g. private mode).
  }
  return window.innerWidth < 768 ? 'timeGridDay' : 'timeGridWeek';
}

// White text is readable on each of these.
const laneColors = ['#2563eb', '#7c3aed', '#0f766e', '#be185d', '#b45309', '#4d7c0f'];
const otherColor = '#525252';

type OpenDialog =
  | { name: 'new'; time?: BlockTime; taskId?: string }
  | { name: 'block'; key: string }
  | { name: 'moved'; block: TimeBlock; time: BlockTime; undo: () => void }
  | { name: 'settings' };

/** When an entry is after it was dragged or resized. */
function timeOf(event: EventApi, before?: BlockTime): BlockTime {
  const start = event.start!;
  if (event.allDay) return looseTime(start, before?.kind === 'loose' ? before.part : 'any');
  return fixedTime(start, event.end ?? new Date(start.getTime() + HOUR));
}

/** The calendar, with the tasks to plan next to it. */
export const CalendarView: React.FC<CalendarViewProps> = ({ tasks, onOpenTask }) => {
  const { tasks: allTasks, contexts, columns } = useStore();
  const { planning } = usePlanning();
  const { blocks, period, loadFailed, show, load, add, change } = useCalendar();
  const controller = useCalendarController();
  const [view, setView] = useState(readView);
  const [dialog, setDialog] = useState<OpenDialog | null>(null);

  // Show changes from other devices when the user comes back, as the board does.
  useEffect(() => {
    const onReturn = () => {
      if (document.visibilityState === 'visible') load();
    };
    document.addEventListener('visibilitychange', onReturn);
    window.addEventListener('focus', onReturn);
    return () => {
      document.removeEventListener('visibilitychange', onReturn);
      window.removeEventListener('focus', onReturn);
    };
  }, [load]);

  const done = doneColumnId(columns);
  const laneColor = (contextId: string) => {
    const index = contexts.findIndex(c => c.id === contextId);
    return index < 0 ? otherColor : laneColors[index % laneColors.length];
  };
  const taskOf = (block: TimeBlock) => allTasks.find(t => t.id === block.taskId);

  const events = useMemo(() => blocks.map((block): EventInput => {
    const task = allTasks.find(t => t.id === block.taskId);
    const lane = task ? contexts.findIndex(c => c.id === task.contextId) : -1;
    const { time } = block;
    const title = task?.title ?? block.title;
    const isSaved = !block.id.startsWith('unsaved-');
    return {
      id: entryKey(block),
      ...(view !== 'dayGridMonth' && isBackdrop(block) && { display: 'background' }),
      color: lane < 0 ? otherColor : laneColors[lane % laneColors.length],
      className: `${isSaved ? 'cursor-pointer' : ''} ${task && task.status === done ? 'line-through opacity-60' : ''}`,
      editable: isSaved,
      extendedProps: { saved: isSaved, order: time.kind === 'loose' ? dayPartOrder.indexOf(time.part) : 0 },
      ...(time.kind === 'fixed'
        ? { title, start: time.start, end: time.end }
        : { title: time.part === 'any' ? title : `${dayPartNames[time.part]}: ${title}`, start: time.date, allDay: true, durationEditable: false }),
    };
  }), [blocks, allTasks, contexts, done, view]);

  const unfinished = tasks.filter(t => t.status !== done);
  const plannedIds = new Set(blocks.flatMap(b => b.taskId ?? []));

  const dayHours = planning?.settings.dayHours;
  const isOver = (day: Date) => dayHours !== undefined && plannedHours(blocks, day) > dayHours;
  const fullDays: string[] = [];
  if (period) {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    for (let day = period.start; day < period.end; day = new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1)) {
      if (day >= today && isOver(day)) fullDays.push(day.toLocaleDateString(undefined, { weekday: 'long', month: 'short', day: 'numeric' }));
    }
  }

  const handleMove = (event: EventApi, undo: () => void) => {
    const block = blocks.find(b => entryKey(b) === event.id);
    if (!block) return;
    const time = timeOf(event, block.time);
    if (block.repeat) setDialog({ name: 'moved', block, time, undo });
    else change(block, { time });
  };

  const open = (event: EventApi) => {
    if (event.extendedProps.saved) setDialog({ name: 'block', key: event.id });
  };

  const chooseView = (next: View) => {
    setView(next);
    controller.changeView(next);
    try {
      localStorage.setItem(VIEW_KEY, next);
    } catch {
      // Storage unavailable (e.g. private mode): keep the in-memory state only.
    }
  };

  const selected = dialog?.name === 'block' ? blocks.find(b => entryKey(b) === dialog.key) : undefined;
  const close = () => setDialog(null);

  return (
    <section aria-label="Calendar">
      <div className="flex flex-wrap items-center gap-2 mb-3">
        <button onClick={() => controller.today()} className={secondaryButtonClass}>Today</button>
        <button onClick={() => controller.prev()} aria-label="Earlier" className={secondaryButtonClass}><ChevronLeft size={18} /></button>
        <button onClick={() => controller.next()} aria-label="Later" className={secondaryButtonClass}><ChevronRight size={18} /></button>
        <h2 aria-live="polite" className="flex-1 basis-40 text-lg font-bold text-neutral-100">{controller.view?.title}</h2>
        <select value={view} onChange={e => chooseView(e.target.value as View)} aria-label="Days to show" className={secondaryButtonClass}>
          {Object.entries(views).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
        </select>
        <button onClick={() => setDialog({ name: 'new' })} className={`${secondaryButtonClass} flex items-center gap-2`}>
          <Plus size={16} />
          Plan time
        </button>
        {planning && (
          <button onClick={() => setDialog({ name: 'settings' })} aria-label="Planning settings" title="Settings" className={secondaryButtonClass}>
            <SlidersHorizontal size={18} />
          </button>
        )}
      </div>

      {loadFailed && (
        <p role="alert" className="mb-3 text-sm text-red-300">
          The calendar couldn&apos;t be loaded, so it may be out of date. <button onClick={load} className="underline">Try again</button>
        </p>
      )}
      {fullDays.length > 0 && (
        <p className="mb-3 text-sm text-amber-500">
          More than {dayHours} hours of tasks planned: {fullDays.join('; ')}. Consider leaving room for things that come up.
        </p>
      )}

      <div className="grid gap-4 lg:grid-cols-[16rem_minmax(0,1fr)] lg:h-[calc(100vh-13rem)] lg:min-h-[32rem]">
        <div className="app-calendar min-w-0 h-[70vh] lg:h-auto lg:min-h-0 lg:order-last">
          <FullCalendar
            controller={controller}
            plugins={[classicTheme, timeGridPlugin, dayGridPlugin, interactionPlugin]}
            colorScheme="dark"
            height="100%"
            headerToolbar={false}
            initialView={view}
            titleFormat={{ month: 'short', day: 'numeric', year: 'numeric' }}
            views={{
              threeDays: { type: 'timeGrid', duration: { days: 3 } },
              workWeek: { type: 'timeGridWeek', weekends: false },
              dayGridMonth: { dayMaxEvents: true, titleFormat: { month: 'long', year: 'numeric' } },
            }}
            locale={navigator.language}
            nowIndicator
            scrollTime="07:00"
            snapDuration="00:15"
            allDayHeaderContent="Loose"
            events={events}
            eventOrder="order,start,title"
            editable
            droppable
            selectable
            selectMirror
            // A click is handled by dateClick, which also gets taps.
            selectMinDistance={5}
            unselectAuto={false}
            datesSet={info => { show(info.start, info.end); }}
            dayHeaderContent={info => {
              const hours = info.view.type === 'dayGridMonth' ? 0 : plannedHours(blocks, info.date);
              return (
                <span className="block text-center">
                  {info.text}
                  {hours > 0 && (
                    <span className={`block text-xs font-normal ${dayHours !== undefined && hours > dayHours ? 'text-amber-500' : 'text-neutral-400'}`}>
                      {hoursText(hours)} planned
                    </span>
                  )}
                </span>
              );
            }}
            eventReceive={({ event, draggedEl, revert }) => {
              revert(); // the store adds it
              if (draggedEl.dataset.taskId) add({ taskId: draggedEl.dataset.taskId, time: timeOf(event) });
            }}
            eventDrop={({ event, revert }) => handleMove(event, revert)}
            eventResize={({ event, revert }) => handleMove(event, revert)}
            // Only the title of a long entry opens it. The rest is free for planning tasks.
            backgroundEventContent={({ event }) => (
              <button data-entry-title disabled={!event.extendedProps.saved} onClick={() => open(event)} className="relative z-10 px-1 text-left text-xs text-neutral-300 hover:text-white hover:underline cursor-pointer">
                {event.title}
              </button>
            )}
            eventClick={({ event }) => {
              if (event.display !== 'background') open(event);
            }}
            dateClick={({ date, allDay, jsEvent }) => {
              if ((jsEvent.target as Element).closest('[data-entry-title]')) return;
              setDialog({ name: 'new', time: allDay ? looseTime(date) : fixedTime(date, new Date(date.getTime() + HOUR)) });
            }}
            select={({ start, end, allDay, view: { calendar } }) => {
              calendar.unselect();
              setDialog({ name: 'new', time: allDay ? looseTime(start) : fixedTime(start, end) });
            }}
          />
        </div>
        <CalendarTasks tasks={unfinished} plannedIds={plannedIds} laneColor={laneColor} onPlan={task => setDialog({ name: 'new', taskId: task.id })} />
      </div>

      {dialog?.name === 'new' && (
        <BlockModal
          suggested={dialog.time}
          taskId={dialog.taskId}
          tasks={unfinished}
          within={dialog.time && backdropAt(blocks, dialog.time)}
          onOpenBlock={block => setDialog({ name: 'block', key: entryKey(block) })}
          onOpenTask={onOpenTask}
          onClose={close}
        />
      )}
      {selected && (
        <BlockModal key={entryKey(selected)} block={selected} task={taskOf(selected)} tasks={unfinished} onOpenTask={onOpenTask} onClose={close} />
      )}
      {dialog?.name === 'moved' && (
        <Modal title="This entry repeats" onClose={() => { dialog.undo(); close(); }}>
          <p className="text-sm text-neutral-300">Which entries do you want to move?</p>
          <div className="flex flex-wrap justify-end gap-2">
            <button onClick={() => { change(dialog.block, { time: dialog.time }, 'later'); close(); }} className={secondaryButtonClass}>This and later ones</button>
            <button autoFocus onClick={() => { change(dialog.block, { time: dialog.time }, 'one'); close(); }} className={primaryButtonClass}>Only this one</button>
          </div>
        </Modal>
      )}
      {dialog?.name === 'settings' && planning && <PlanningSettingsModal settings={planning.settings} onClose={close} />}
    </section>
  );
};
