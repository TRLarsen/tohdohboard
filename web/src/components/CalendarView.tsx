'use client';

import React, { useEffect, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight, Plus, SlidersHorizontal } from 'lucide-react';
import type { BlockTime, CalendarEvent, Task, TimeBlock, WorkSession } from '@/types';
import { doneColumnId, withFields } from '@/lib/board';
import { dayOf, entryKey, eventSpan, eventTitle, plannedHours, stretchesHours, timeText } from '@/lib/calendar';
import { currentTask, daysOf, deadlineOf, defaultLanes, draggedTime, drawnSpan, isDetailed, isOutside, rowsFor, scaleFor, snapFor, startOf, step, viewNames, type View } from '@/lib/timeline';
import { listOf } from '@/lib/focus';
import { useCalendar } from '@/store/useCalendar';
import { useFocus } from '@/store/useFocus';
import { usePlanning } from '@/store/usePlanning';
import { useStore } from '@/store/useStore';
import { BlockModal } from './BlockModal';
import { CalendarTasks } from './CalendarTasks';
import { EventModal } from './EventModal';
import { Modal, primaryButtonClass, secondaryButtonClass } from './Modal';
import { PlanningSettingsModal } from './PlanningSettingsModal';
import { TimingDiagram } from './TimingDiagram';
import { useTimeDrag } from './useTimeDrag';
import { WorkModal } from './WorkModal';

interface CalendarViewProps {
  /** The tasks to plan, finished ones included. */
  tasks: Task[];
  onOpenTask: (task: Task) => void;
}

// The view is a preference of this device.
const VIEW_KEY = 'tohdohboard-calendar-view';

function readView(): View {
  try {
    const stored = localStorage.getItem(VIEW_KEY);
    if (stored && stored in viewNames) return stored as View;
  } catch {
    // Storage unavailable (e.g. private mode).
  }
  return 'day';
}

/** The day that weeks start on for the user, 0 for Sunday. */
function firstWeekday(): number {
  const locale = new Intl.Locale(navigator.language) as Intl.Locale & { getWeekInfo?: () => { firstDay: number } };
  return (locale.getWeekInfo?.().firstDay ?? 7) % 7;
}

function periodName(view: View, days: Date[]): string {
  if (view === 'month') return days[0].toLocaleDateString(undefined, { month: 'long', year: 'numeric' });
  if (view === 'day') return days[0].toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' });
  return new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', year: 'numeric' }).formatRange(days[0], days[days.length - 1]);
}

/** What the buttons to other periods call the period of a view. */
const periodNames: Record<View, string> = {
  day: 'day', threeDays: '3 days', workWeek: 'work week', week: 'week', sprint: 'sprint', month: 'month',
};

type OpenDialog =
  | { name: 'new' | 'newWork'; time?: BlockTime; taskId?: string }
  | { name: 'block'; key: string }
  | { name: 'moved'; block: TimeBlock; time: BlockTime }
  | { name: 'work'; session: WorkSession; title: string }
  | { name: 'event'; event: CalendarEvent }
  | { name: 'settings' };

function suggestedWork(time: BlockTime) {
  const [start, end] = drawnSpan(time);
  return { start, end };
}

/** The calendar: a timing diagram with a line for each task, next to the tasks to plan. */
export const CalendarView: React.FC<CalendarViewProps> = ({ tasks, onOpenTask }) => {
  const { tasks: allTasks, contexts, columns, serverChanges, updateTask } = useStore();
  const { planning } = usePlanning();
  const { focus, isOn: focusIsOn } = useFocus();
  const { blocks, sessions, google, eventsState, loadFailed, show, load, loadEvents, add, change } = useCalendar();
  const [view, setView] = useState(readView);
  const [now, setNow] = useState(() => new Date());
  const [anchor, setAnchor] = useState(now);
  const [allHours, setAllHours] = useState(false);
  // Null until the user chooses. See `defaultLanes`.
  const [chosenLanes, setChosenLanes] = useState<Set<string> | null>(null);
  const [dialog, setDialog] = useState<OpenDialog | null>(null);
  const axisRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const timer = setInterval(() => {
      setNow(new Date());
      // What counts of work that goes on changes with time.
      if (document.visibilityState === 'visible' && useCalendar.getState().sessions.some(s => !s.end)) load();
    }, 30_000);
    return () => clearInterval(timer);
  }, [load]);

  // The server reads Google at most once a minute.
  const connected = google?.connected;
  const eventsFailed = eventsState === 'failed';
  useEffect(() => {
    if (!connected && !eventsFailed) return;
    const timer = setInterval(() => {
      if (document.visibilityState === 'visible') loadEvents();
    }, 60_000);
    return () => clearInterval(timer);
  }, [connected, eventsFailed, loadEvents]);

  const sprint = planning?.sprint ?? undefined;
  const days = daysOf(view, anchor, firstWeekday(), sprint);
  const [firstTime, lastTime] = [days[0].getTime(), days[days.length - 1].getTime()];
  useEffect(() => {
    const last = new Date(lastTime);
    show(new Date(firstTime), new Date(last.getFullYear(), last.getMonth(), last.getDate() + 1));
  }, [show, firstTime, lastTime]);

  const period = view === 'sprint' && !sprint ? '2 weeks' : periodNames[view];
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const direction = { ArrowLeft: -1, ArrowRight: 1 }[e.key] as 1 | -1 | undefined;
      if (!direction || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
      // The arrows have another meaning in form controls, and dialogs are in front of the calendar.
      if (e.target instanceof Element && e.target.closest('input, select, textarea')) return;
      if (document.querySelector('[role="dialog"]')) return;
      e.preventDefault();
      setAnchor(current => step(view, current, direction, sprint));
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [view, sprint]);

  // Moving a task to another column changes its worked time.
  useEffect(() => {
    load();
  }, [load, serverChanges]);

  // Show changes from other devices when the user comes back, as the board does.
  useEffect(() => {
    const onReturn = () => {
      if (document.visibilityState !== 'visible') return;
      setNow(new Date());
      load();
      loadEvents();
    };
    document.addEventListener('visibilitychange', onReturn);
    window.addEventListener('focus', onReturn);
    return () => {
      document.removeEventListener('visibilitychange', onReturn);
      window.removeEventListener('focus', onReturn);
    };
  }, [load, loadEvents]);

  const detailed = isDetailed(view);
  const isToday = now.getTime() >= firstTime && now.getTime() < lastTime + 24 * 60 * 60 * 1000;
  // Days without a time don't stretch the hours.
  const setTimes = tasks.flatMap(t => [t.startTime && startOf(t), t.dueTime && deadlineOf(t)]).filter(d => d instanceof Date);
  // Those of the last period stay until the new ones have been read.
  const periodEnd = new Date(days[days.length - 1].getFullYear(), days[days.length - 1].getMonth(), days[days.length - 1].getDate() + 1);
  const events = (google?.events ?? []).filter(event => {
    const [start, end] = eventSpan(event);
    return start < periodEnd && (end > days[0] || start >= days[0]);
  });
  const fitted = scaleFor(days, blocks, [...sessions, ...events.filter(stretchesHours)], detailed && isToday ? [...setTimes, now] : setTimes);
  const scale = allHours ? { ...fitted, from: 0, to: 24 } : fitted;

  // Such as a night's sleep, for which the hours aren't stretched.
  const outside = events.filter(event => event.end !== event.start && isOutside(scale, eventSpan(event)));

  const doneColumn = doneColumnId(columns);
  const shownTaskIds = new Set(tasks.map(t => t.id));
  // The sprint filter hides tasks, also those with planned time.
  const hidden = new Set(allTasks.filter(t => !shownTaskIds.has(t.id)).map(t => t.id));
  const rows = rowsFor(scale, detailed, tasks, blocks.filter(b => !b.taskId || !hidden.has(b.taskId)), sessions, {
    doneColumn,
    always: view === 'sprint' ? new Set(sprint?.tasks.map(t => t.taskId)) : undefined,
  });
  const others = blocks.filter(b => !b.taskId);

  const current = currentTask(allTasks, sessions, planning?.settings.workColumn);
  const count = (id: string) => rows.filter(r => r.task?.contextId === id).length;
  const shownLanes = contexts.map(c => c.id).filter(id => count(id) > 0);
  const defaults = defaultLanes(contexts.map(c => ({ id: c.id, count: count(c.id) })), current?.contextId, focusIsOn ? focus.contextIds : []);
  const openLanes = chosenLanes ?? new Set(defaults);
  const toggleLane = (id: string) => {
    const lanes = new Set(openLanes);
    if (!lanes.delete(id)) lanes.add(id);
    setChosenLanes(lanes);
  };

  const dayHours = planning?.settings.dayHours;
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const fullDays = days
    .filter(day => day >= today && dayHours !== undefined && plannedHours(blocks, day) > dayHours)
    .map(day => day.toLocaleDateString(undefined, { weekday: 'long', month: 'short', day: 'numeric' }));

  const { preview, start: startDrag } = useTimeDrag(axisRef, scale, (drag, time) => {
    if ('task' in drag) {
      const { task } = drag;
      const date = dayOf(time);
      const clock = time.kind === 'fixed' ? timeText(new Date(time.start)) : undefined;
      const changed = withFields(task, { ...task, ...(drag.kind === 'start' ? { startDate: date, startTime: clock } : { dueDate: date, dueTime: clock }) });
      if (changed.startDate !== task.startDate || changed.startTime !== task.startTime
        || changed.dueDate !== task.dueDate || changed.dueTime !== task.dueTime) updateTask(changed, task);
    } else if (drag.kind === 'new') {
      add({ taskId: drag.taskId, time });
    } else if (drag.kind === 'select') {
      setDialog({ name: drag.worked ? 'newWork' : 'new', time, taskId: drag.taskId });
    } else if (JSON.stringify(time) !== JSON.stringify(drag.block.time)) {
      if (drag.block.repeat) setDialog({ name: 'moved', block: drag.block, time });
      else change(drag.block, { time });
    }
  });

  const chooseView = (next: View) => {
    setView(next);
    // From a longer view that shows today, go to today.
    if (isToday) setAnchor(now);
    try {
      localStorage.setItem(VIEW_KEY, next);
    } catch {
      // Storage unavailable (e.g. private mode): keep the in-memory state only.
    }
  };

  const unfinished = tasks.filter(t => t.status !== doneColumn);
  const plannedIds = new Set(blocks.flatMap(b => b.taskId ?? []));
  const workColumn = columns.find(c => c.id === planning?.settings.workColumn)?.name;
  const selected = dialog?.name === 'block' ? blocks.find(b => entryKey(b) === dialog.key) : undefined;
  const close = () => setDialog(null);

  return (
    <section aria-label="Calendar">
      <div className="flex flex-wrap items-center gap-2 mb-3">
        <button onClick={() => setAnchor(step(view, anchor, -1, sprint))} aria-label={`Previous ${period}`} title={`Previous ${period} (left arrow key)`} className={stepClass}>
          <ChevronLeft size={18} />
          <span className="hidden sm:inline">Previous</span>
        </button>
        <button onClick={() => setAnchor(new Date())} className={secondaryButtonClass}>Today</button>
        <button onClick={() => setAnchor(step(view, anchor, 1, sprint))} aria-label={`Next ${period}`} title={`Next ${period} (right arrow key)`} className={stepClass}>
          <span className="hidden sm:inline">Next {period}</span>
          <ChevronRight size={18} />
        </button>
        <h2 aria-live="polite" className="flex-1 basis-40 text-lg font-bold text-neutral-100">{periodName(view, days)}</h2>
        <label className="flex items-center gap-2 px-2 py-2 text-sm text-neutral-300">
          <input type="checkbox" checked={allHours} onChange={e => setAllHours(e.target.checked)} className="h-4 w-4 accent-blue-600" />
          All 24 hours
        </label>
        <select value={view} onChange={e => chooseView(e.target.value as View)} aria-label="Days to show" className={secondaryButtonClass}>
          {Object.entries(viewNames).map(([id, name]) => <option key={id} value={id}>{id === 'sprint' && !sprint ? '2 weeks' : name}</option>)}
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
      {eventsFailed && connected !== false && !loadFailed && (
        <p role="status" className="mb-3 text-sm text-amber-500">
          Events from Google Calendar couldn&apos;t be loaded, so they may be missing or out of date. <button onClick={loadEvents} className="underline">Try again</button>
        </p>
      )}
      {google?.problems.map(problem => <p key={problem} role="status" className="mb-3 text-sm text-amber-500 break-words">{problem} Events may be missing or out of date.</p>)}
      {fullDays.length > 0 && (
        <p className="mb-3 text-sm text-amber-500">
          More than {dayHours} hours of tasks planned: {fullDays.slice(0, 3).join('; ')}{fullDays.length > 3 && `; and ${fullDays.length - 3} more`}. Consider leaving room for things that come up.
        </p>
      )}

      <div className="grid items-start gap-6 lg:grid-cols-[16rem_minmax(0,1fr)]">
        <div className="min-w-0 lg:order-last">
          <Legend workColumn={workColumn} hasGoogle={connected} isReading={eventsState === 'loading'} />
          {!detailed && shownLanes.length > 1 && (
            <div className="flex gap-4 mb-3 text-sm">
              <button onClick={() => setChosenLanes(new Set(contexts.map(c => c.id)))} disabled={shownLanes.every(id => openLanes.has(id))} className={foldClass}>Expand all</button>
              <button onClick={() => setChosenLanes(null)} disabled={chosenLanes === null} className={foldClass}>
                Only {listOf(contexts.filter(c => defaults.includes(c.id)).map(c => c.name))}{defaults.length === 1 && defaults[0] === current?.contextId && ' (current task)'}
              </button>
            </div>
          )}
          {outside.length > 0 && (
            <p className="mb-3 text-xs text-neutral-400">
              Outside the hours shown: {[...new Set(outside.map(eventTitle))].slice(0, 3).join(', ')}{new Set(outside.map(eventTitle)).size > 3 && ' and more'}. <button onClick={() => setAllHours(true)} className="underline">Show all 24 hours</button>
            </p>
          )}
          <TimingDiagram
            scale={scale}
            detailed={detailed}
            rows={rows}
            others={others}
            events={events.filter(event => !outside.includes(event))}
            onOpenEvent={event => setDialog({ name: 'event', event })}
            blocks={blocks}
            dayHours={dayHours}
            contexts={contexts}
            goals={planning?.goals ?? []}
            doneColumn={doneColumn}
            now={now}
            openLanes={openLanes}
            currentLane={current?.contextId}
            onToggleLane={toggleLane}
            axisRef={axisRef}
            preview={preview}
            onDrag={startDrag}
            onOpenBlock={block => setDialog({ name: 'block', key: entryKey(block) })}
            onOpenWork={(session, title) => setDialog({ name: 'work', session, title })}
            onOpenTask={onOpenTask}
            onClickTime={(x, taskId, worked) => setDialog({
              name: worked ? 'newWork' : 'new', taskId, time: draggedTime(scale, { kind: 'new' }, x, x, snapFor(scale, axisRef.current?.offsetWidth ?? 0)),
            })}
          />
        </div>
        <CalendarTasks
          tasks={unfinished}
          plannedIds={plannedIds}
          onOpenTask={onOpenTask}
          onPlan={task => setDialog({ name: 'new', taskId: task.id })}
          onDrag={(event, task) => startDrag(event, { kind: 'new', taskId: task.id })}
        />
      </div>

      {dialog?.name === 'new' && (
        <BlockModal suggested={dialog.time} taskId={dialog.taskId} tasks={unfinished} onAddWork={taskId => setDialog({ name: 'newWork', taskId })} onOpenTask={onOpenTask} onClose={close} />
      )}
      {selected && (
        <BlockModal key={entryKey(selected)} block={selected} task={allTasks.find(t => t.id === selected.taskId)} tasks={unfinished} onOpenTask={onOpenTask} onClose={close} />
      )}
      {dialog?.name === 'moved' && (
        <Modal title="This entry repeats" onClose={close}>
          <p className="text-sm text-neutral-300">Which entries do you want to change?</p>
          <div className="flex flex-wrap justify-end gap-2">
            <button onClick={() => { change(dialog.block, { time: dialog.time }, 'later'); close(); }} className={secondaryButtonClass}>This and later ones</button>
            <button autoFocus onClick={() => { change(dialog.block, { time: dialog.time }, 'one'); close(); }} className={primaryButtonClass}>Only this one</button>
          </div>
        </Modal>
      )}
      {dialog?.name === 'newWork' && (
        <WorkModal suggested={dialog.time && suggestedWork(dialog.time)} taskId={dialog.taskId} tasks={tasks} now={now} onClose={close} />
      )}
      {dialog?.name === 'work' && <WorkModal session={dialog.session} title={dialog.title} tasks={tasks} now={now} onClose={close} />}
      {dialog?.name === 'event' && <EventModal event={dialog.event} onClose={close} />}
      {dialog?.name === 'settings' && planning && <PlanningSettingsModal settings={planning.settings} onClose={close} />}
    </section>
  );
};

const stepClass = `${secondaryButtonClass} flex items-center gap-1`;

const foldClass = 'text-neutral-300 hover:text-white underline underline-offset-4 decoration-neutral-600 disabled:text-neutral-600 disabled:no-underline disabled:pointer-events-none';

const Legend: React.FC<{ workColumn?: string; hasGoogle?: boolean; isReading: boolean }> = ({ workColumn, hasGoogle, isReading }) => (
  <ul className="flex flex-wrap gap-x-5 gap-y-1 mb-4 text-xs text-neutral-400">
    <li className="flex items-center gap-2"><span className="w-6 h-3 border-x-2 border-neutral-200 bg-[linear-gradient(#e5e5e5,#e5e5e5)] bg-[length:100%_2px] bg-center bg-no-repeat" />Start to deadline</li>
    <li className="flex items-center gap-2"><span className="w-5 h-3.5 rounded-sm border border-dashed border-blue-400 bg-blue-950" />Planned</li>
    <li className="flex items-center gap-2"><span className="w-5 h-3.5 rounded-sm bg-blue-600" />Worked{workColumn && ` (in ${workColumn})`}</li>
    <li className="flex items-center gap-2"><span className="w-5 h-3.5 rounded-sm bg-red-600" />Worked after the deadline</li>
    {hasGoogle && <li className="flex items-center gap-2"><span className="w-5 h-3.5 rounded-sm bg-violet-900" />Google Calendar<span role="status">{isReading && ' (reading…)'}</span></li>}
  </ul>
);
