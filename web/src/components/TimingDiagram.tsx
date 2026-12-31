'use client';

import React, { useEffect, useState, type RefObject } from 'react';
import { ChevronDown, ChevronRight, Pencil } from 'lucide-react';
import type { BlockTime, CalendarEvent, Context, GoalStatus, Task, TimeBlock, WorkSession } from '@/types';
import { formatDueDate } from '@/lib/board';
import { dateText, dayPartNames, entryKey, eventSpan, eventTitle, eventWords, hoursText, localDate, plannedHours } from '@/lib/calendar';
import { deadlineOf, countedMinutes, drawnSpan, dueText, durationText, isSplit, levels, minutesOver, position, snapFor, startOf, workedParts, type Row, type Scale } from '@/lib/timeline';
import type { Drag } from './useTimeDrag';

interface TimingDiagramProps {
  scale: Scale;
  /** Shows hours, and planned time above worked time. */
  detailed: boolean;
  rows: Row[];
  /** Entries that aren't tasks. */
  others: TimeBlock[];
  /** Events from Google Calendar. */
  events: CalendarEvent[];
  onOpenEvent: (event: CalendarEvent) => void;
  /** All blocks, for the hours planned per day. */
  blocks: TimeBlock[];
  dayHours?: number;
  contexts: Context[];
  goals: GoalStatus[];
  doneColumn?: string;
  now: Date;
  /** The swimlanes that are unfolded. */
  openLanes: Set<string>;
  /** The swimlane of the task that is being worked on. It stands out. */
  currentLane?: string;
  onToggleLane: (contextId: string) => void;
  axisRef: RefObject<HTMLDivElement | null>;
  preview: { drag: Drag; time: BlockTime } | null;
  onDrag: (event: React.PointerEvent, drag: Drag) => void;
  onOpenBlock: (block: TimeBlock) => void;
  onOpenWork: (session: WorkSession, title: string) => void;
  onOpenTask: (task: Task) => void;
  /** Free time was clicked at a position, on the line of a task or on none. `worked` as in `Drag`. */
  onClickTime: (x: number, taskId?: string, worked?: boolean) => void;
}

const isSaved = (block: TimeBlock) => !block.id.startsWith('unsaved-');
const eventKey = (event: CalendarEvent) => `${event.calendarId} ${event.id}`;
/** In pixels, so that short events can be seen and clicked. */
const MIN_EVENT_WIDTH = 8;
const percent = (part: number) => `${part * 100}%`;

const clock = (d: Date) => d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });

/** A block's time in words. */
export const timeWords = (time: BlockTime) =>
  (time.kind === 'fixed' ? `${clock(new Date(time.start))} – ${clock(new Date(time.end))}` : dayPartNames[time.part]);

function hourName(hour: number): string {
  if (hour === 12) return 'Noon';
  return new Date(2024, 0, 1, hour).toLocaleTimeString(undefined, { hour: 'numeric' });
}

// Labels are above the lines on a phone, and left of them where there is room.
const labelled = 'md:grid md:grid-cols-[13rem_minmax(0,1fr)]';

/** The part of a line between two times. */
const Span: React.FC<{ scale: Scale; from: Date; to: Date; className: string; style?: React.CSSProperties; children?: React.ReactNode }> = ({ scale, from, to, className, style, children }) => {
  const [left, right] = [position(scale, from), position(scale, to)];
  if (right <= left) return null;
  return <span className={`absolute ${className}`} style={{ left: percent(left), width: percent(right - left), ...style }}>{children}</span>;
};

export const TimingDiagram: React.FC<TimingDiagramProps> = props => {
  const { scale, detailed, rows, others, events, onOpenEvent, blocks, dayHours, contexts, goals, now, openLanes, currentLane, onToggleLane, axisRef, preview, onDrag, onOpenBlock, onClickTime } = props;
  const [width, setWidth] = useState(0);
  useEffect(() => {
    if (!axisRef.current) return;
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(axisRef.current);
    return () => observer.disconnect();
  }, [axisRef]);

  const showsNow = now >= scale.days[0] && now < scale.end;
  const nowX = position(scale, now);
  const dayWidth = width / scale.days.length;
  const hourWidth = dayWidth / (scale.to - scale.from);
  const isLong = scale.days.length > 7;

  // Every hour has a line if there is room, and as many labels as fit.
  const hourStep = [1, 2, 3, 4, 6].find(h => h * hourWidth >= 14) ?? 12;
  const labelStep = [1, 2, 3, 4, 6].find(h => h % hourStep === 0 && h * hourWidth >= 64) ?? 12;
  const hours = (each: number) => Array.from({ length: scale.to - scale.from }, (_, i) => scale.from + i).filter(h => h % each === 0);
  const nearNow = (x: number) => showsNow && Math.abs(x - nowX) * width < 48;

  const lanes = contexts
    .map(lane => ({ lane, rows: rows.filter(r => r.task?.contextId === lane.id) }))
    .filter(({ rows }) => rows.length > 0);
  const gone = rows.filter(r => !contexts.some(c => c.id === r.task?.contextId));
  const rowHeight = detailed ? (rows.length <= 4 ? 104 : rows.length <= 8 ? 80 : 60) : 44;

  const line = (row: Row, indented = false) => (
    <TaskLine key={row.id} {...props} row={row} height={rowHeight} width={width} indented={indented} />
  );

  const spans = others.map(b => drawnSpan(b.time));
  const levelOf = levels(spans);
  // An event without a length would be invisible.
  const eventSpans = events.map(eventSpan).map(([start, end]): [Date, Date] => [start, end > start ? end : new Date(start.getTime() + 15 * 60_000)]);
  // `width` is 0 until the diagram has been measured.
  // In long views many events are drawn wider than they are, and shouldn't cover each other.
  const eventLevels = levels(eventSpans.map(([start, end]): [Date, Date] => {
    const [left, right] = [start, end].map(d => position(scale, d) * (width || 1000));
    return [new Date(left * 1000), new Date(Math.max(right, left + MIN_EVENT_WIDTH) * 1000)];
  }));
  const draggedKey = preview && 'block' in preview.drag ? entryKey(preview.drag.block) : null;

  const previewLabel = preview && (
    <span className={`absolute top-1 px-2 py-1 whitespace-nowrap text-xs font-semibold text-white bg-blue-700 rounded shadow-lg ${position(scale, drawnSpan(preview.time)[0]) > 0.6 ? 'right-0' : 'left-0'}`}>
      {'task' in preview.drag
        ? `${preview.drag.kind === 'start' ? 'Start' : 'Deadline'}: ${dayWords(preview.time)}${preview.time.kind === 'fixed' ? `, ${clock(new Date(preview.time.start))}` : ''}`
        : `${dayWords(preview.time)}, ${timeWords(preview.time)}`}
    </span>
  );

  return (
    <div className="relative select-none">
      {/* The time axis behind the lines. */}
      <div ref={axisRef} aria-hidden="true" className="absolute inset-y-0 left-0 right-0 md:left-52 pointer-events-none">
        <div className="absolute inset-x-0 top-14 bottom-0">
          {!isLong && others.map((block, i) => (
            <Span key={entryKey(block)} scale={scale} from={spans[i][0]} to={spans[i][1]} className="inset-y-0 bg-neutral-500/15 border-x border-neutral-600/50" />
          ))}
          {detailed && events.map((event, i) => !event.allDay && (
            <Span key={eventKey(event)} scale={scale} from={eventSpans[i][0]} to={eventSpans[i][1]} className="inset-y-0 bg-violet-500/10 border-x border-violet-400/30" />
          ))}
          {scale.days.map((day, i) => (
            <React.Fragment key={i}>
              <span
                className={`absolute inset-y-0 border-l ${isLong && i > 0 && i % 7 === 0 ? 'border-neutral-600' : 'border-neutral-800'}`}
                style={{ left: percent(i / scale.days.length) }}
              />
              {detailed && hours(hourStep).filter(h => h > scale.from).map(h => (
                <span key={h} className="absolute inset-y-0 border-l border-neutral-800/70" style={{ left: percent((i + (h - scale.from) / (scale.to - scale.from)) / scale.days.length) }} />
              ))}
            </React.Fragment>
          ))}
          <span className="absolute inset-y-0 right-0 border-r border-neutral-800" />
        </div>
      </div>

      {/* The names of the days, weeks and hours. */}
      <div className={`${labelled} h-14`}>
        <div />
        <div className="relative h-14 text-xs text-neutral-400">
          {isLong
            ? scale.days.filter((_, i) => i % 7 === 0).map((day, week) => (
              <span key={week} className="absolute top-1 text-center truncate" style={{ left: percent((week * 7) / scale.days.length), width: percent(Math.min(7, scale.days.length - week * 7) / scale.days.length) }}>
                Week {week + 1}
              </span>
            ))
            : scale.days.map((day, i) => {
              const planned = plannedHours(blocks, day);
              return (
                <span key={i} className={`absolute top-0 px-0.5 leading-tight ${scale.days.length > 1 ? 'text-center' : ''}`} style={{ left: percent(i / scale.days.length), width: percent(1 / scale.days.length) }}>
                  {/* A single day is named above the diagram. */}
                  {scale.days.length > 1 && (
                    <span className="block truncate text-sm text-neutral-200">
                      {day.toLocaleDateString(undefined, { weekday: dayWidth < 60 ? 'narrow' : 'short' })} {day.getDate()}
                    </span>
                  )}
                  {planned > 0 && (
                    <span className={`block truncate ${dayHours !== undefined && planned > dayHours ? 'text-amber-500' : ''}`}>
                      {hoursText(planned)}{dayWidth >= 90 && ' planned'}
                    </span>
                  )}
                </span>
              );
            })}
          {isLong && scale.days.map((day, i) => !nearNow((i + 0.5) / scale.days.length) && (dayWidth >= 18 || i % 7 === 0) && (
            <span key={i} className="absolute bottom-0.5 text-center text-neutral-500" style={{ left: percent(i / scale.days.length), width: percent(1 / scale.days.length) }}>{day.getDate()}</span>
          ))}
          {detailed && scale.days.map((_, i) => hours(labelStep).map(h => {
            const x = (i + (h - scale.from) / (scale.to - scale.from)) / scale.days.length;
            return !nearNow(x) && (
              <span key={`${i} ${h}`} className={`absolute bottom-0.5 whitespace-nowrap ${x > 0.02 ? '-translate-x-1/2' : ''}`} style={{ left: percent(x) }}>{hourName(h)}</span>
            );
          }))}
          {showsNow && <span className="absolute bottom-0.5 -translate-x-1/2 font-bold text-neutral-100" style={{ left: percent(nowX) }}>Now</span>}
        </div>
      </div>

      <div className="relative">
        {events.length > 0 && (
          <div className={labelled}>
            <h3 className="self-center text-xs text-neutral-500">Google Calendar</h3>
            <Track onDrag={onDrag} onClickTime={onClickTime} height={(Math.max(...eventLevels) + 1) * 26 + 6}>
              {events.map((event, i) => (
                <Span key={eventKey(event)} scale={scale} from={eventSpans[i][0]} to={eventSpans[i][1]} className="" style={{ top: eventLevels[i] * 26 + 3, minWidth: MIN_EVENT_WIDTH }}>
                  <button
                    // Capturing keeps an attempt to drag it from ending as a click on the free time below.
                    onPointerDown={e => { e.stopPropagation(); e.currentTarget.setPointerCapture(e.pointerId); }}
                    onClick={e => { e.stopPropagation(); onOpenEvent(event); }}
                    aria-label={`${eventTitle(event)}, ${eventWords(event)}, from Google Calendar`}
                    title={`${eventTitle(event)}, ${eventWords(event)}`}
                    className="block w-full h-6 px-1 truncate text-xs text-violet-200 bg-violet-900/60 hover:bg-violet-800 rounded cursor-pointer"
                  >
                    {width * (position(scale, eventSpans[i][1]) - position(scale, eventSpans[i][0])) >= 30 && eventTitle(event)}
                  </button>
                </Span>
              ))}
            </Track>
          </div>
        )}
        {others.length > 0 && (
          <div className={labelled}>
            <h3 className="self-center text-xs text-neutral-500">Other plans</h3>
            <Track onDrag={onDrag} onClickTime={onClickTime} height={(Math.max(...levelOf) + 1) * 26 + 6}>
              {others.map((block, i) => (
                <Span key={entryKey(block)} scale={scale} from={spans[i][0]} to={spans[i][1]} className="min-w-2" style={{ top: levelOf[i] * 26 + 3 }}>
                  <button
                    onPointerDown={e => { if (isSaved(block)) onDrag(e, { kind: 'move', block }); }}
                    onClick={e => { e.stopPropagation(); if (isSaved(block)) onOpenBlock(block); }}
                    aria-label={`${block.title}, ${dayWords(block.time)}, ${timeWords(block.time)}`}
                    title={`${block.title}, ${timeWords(block.time)}`}
                    className={`block w-full h-6 px-1 truncate text-xs text-neutral-300 hover:text-white rounded touch-none cursor-pointer ${isLong ? 'bg-neutral-700' : 'hover:bg-neutral-600/60'} ${draggedKey === entryKey(block) ? 'opacity-40' : ''}`}
                  >
                    {width * (position(scale, spans[i][1]) - position(scale, spans[i][0])) >= 30 && block.title}
                  </button>
                </Span>
              ))}
            </Track>
          </div>
        )}

        {detailed ? rows.map(row => line(row)) : (
          <>
            {lanes.map(({ lane, rows }) => (openLanes.has(lane.id) ? (
              <section key={lane.id} aria-label={lane.name} className={`relative my-3 pb-2 ${lane.id === currentLane ? 'rounded-lg bg-neutral-500/10 ring-8 ring-neutral-500/10' : ''}`}>
                <button onClick={() => onToggleLane(lane.id)} aria-expanded="true" className="flex items-center gap-1 py-1.5 font-bold text-neutral-100">
                  <ChevronDown size={16} className="text-neutral-500" />
                  {lane.name}
                </button>
                {rows.filter(r => !goals.some(g => g.id === r.task?.goalId)).map(row => line(row))}
                {goals.filter(g => rows.some(r => r.task?.goalId === g.id)).map(goal => (
                  <React.Fragment key={goal.id}>
                    <h4 className="pt-2 text-sm text-neutral-400 truncate">{goal.title}</h4>
                    {rows.filter(r => r.task?.goalId === goal.id).map(row => line(row, true))}
                  </React.Fragment>
                ))}
              </section>
            ) : (
              <div key={lane.id} className={`${labelled} my-1`}>
                <button onClick={() => onToggleLane(lane.id)} aria-expanded="false" className="flex items-center gap-1 min-w-0 py-2 text-left font-semibold text-neutral-400 hover:text-neutral-200">
                  <ChevronRight size={16} className="shrink-0 text-neutral-500" />
                  <span className="truncate">{lane.name}, {rows.length} {rows.length === 1 ? 'task' : 'tasks'}</span>
                </button>
                <Track onDrag={onDrag} onClickTime={onClickTime} height={40}>
                  <span className="absolute inset-x-0 top-1/2 border-t border-neutral-700" />
                  {rows.flatMap(r => [
                    ...r.blocks.map(b => <Span key={entryKey(b)} scale={scale} from={drawnSpan(b.time)[0]} to={drawnSpan(b.time)[1]} className="top-1/2 -translate-y-1/2 h-2.5 min-w-1 bg-blue-400/35 pointer-events-none" />),
                    ...r.sessions.flatMap(s => workedParts(s).map(({ start, end }) => <Span key={`${s.id} ${start.getTime()}`} scale={scale} from={start} to={end} className="top-1/2 -translate-y-1/2 h-2.5 min-w-1 bg-blue-600 pointer-events-none" />)),
                  ])}
                </Track>
              </div>
            )))}
            {gone.length > 0 && (
              <section>
                <h3 className="pt-2 text-sm text-neutral-500">No longer on the board</h3>
                {gone.map(row => line(row, true))}
              </section>
            )}
          </>
        )}

        {rows.length === 0 && (
          <div className="py-16 text-center text-sm text-neutral-500">
            <p className="relative inline-block px-3 py-1 bg-background">No tasks are planned or due here.</p>
          </div>
        )}
        <div className={labelled}>
          <div />
          <Track onDrag={onDrag} onClickTime={onClickTime} height={48} />
        </div>
      </div>

      {/* In front of the lines: the time now, and where a dragged entry would go. */}
      <div aria-hidden="true" className="absolute top-14 bottom-0 left-0 right-0 md:left-52 pointer-events-none">
        {showsNow && <span className="absolute inset-y-0 border-l-2 border-dashed border-blue-500" style={{ left: percent(nowX) }} />}
        {preview && 'task' in preview.drag && preview.time.kind === 'fixed' && (
          // A moment, not a period.
          <span className="absolute inset-y-0 border-l-2 border-blue-400" style={{ left: percent(position(scale, new Date(preview.time.start))) }}>
            {previewLabel}
          </span>
        )}
        {preview && !('task' in preview.drag && preview.time.kind === 'fixed') && (
          <Span scale={scale} from={drawnSpan(preview.time)[0]} to={drawnSpan(preview.time)[1]} className="inset-y-0 min-w-1 bg-blue-500/20 border-x-2 border-blue-400">
            {previewLabel}
          </Span>
        )}
      </div>
    </div>
  );
};

const dayWords = (time: BlockTime) =>
  (time.kind === 'fixed' ? new Date(time.start) : localDate(time.date)).toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });

/** The part of a line where time can be clicked or, with a mouse, selected. */
const Track: React.FC<{
  taskId?: string;
  /** The task whose worked time is shown in the lower half, if it is. */
  workedTaskId?: string;
  height: number;
  onDrag: TimingDiagramProps['onDrag'];
  onClickTime: TimingDiagramProps['onClickTime'];
  children?: React.ReactNode;
}> = ({ taskId, workedTaskId, height, onDrag, onClickTime, children }) => {
  const target = (e: React.MouseEvent) => {
    const { top } = e.currentTarget.getBoundingClientRect();
    const worked = !!workedTaskId && e.clientY > top + height / 2;
    return { taskId: worked ? workedTaskId : taskId, worked };
  };
  return (
    <div
      className="relative cursor-cell"
      style={{ height }}
      onPointerDown={e => { if (e.pointerType !== 'touch') onDrag(e, { kind: 'select', ...target(e) }); }}
      onClick={e => {
        const line = e.currentTarget.getBoundingClientRect();
        const { taskId, worked } = target(e);
        onClickTime((e.clientX - line.left) / line.width, taskId, worked);
      }}
    >
      {children}
    </div>
  );
};

/** One task: its name, the line from its start to its deadline, and its planned and worked time. */
const TaskLine: React.FC<TimingDiagramProps & { row: Row; height: number; width: number; indented: boolean }> = ({
  row, height, width, indented, scale, detailed, contexts, goals, doneColumn, now, preview, onDrag, onOpenBlock, onOpenWork, onOpenTask, onClickTime,
}) => {
  const { task } = row;
  const isDone = !!task && task.status === doneColumn;
  const start = task && startOf(task);
  const deadline = task && deadlineOf(task);
  const goal = goals.find(g => g.id === task?.goalId)?.title ?? contexts.find(c => c.id === task?.contextId)?.name;
  const due = isDone ? 'done' : task?.dueDate && dueText(task, now);

  const worked = row.sessions.flatMap(session => workedParts(session, deadline).map(part => ({ ...part, session })));
  // How long after the deadline it went on: until now, or until the last work on a finished task.
  const lateUntil = !deadline || now <= deadline ? undefined
    : isDone ? worked.filter(w => w.late).map(w => w.end).at(-1) : now;
  const over = detailed ? minutesOver(row, scale) : 0;
  const lastWorked = worked.at(-1);

  const middle = height / 2;
  const boxHeight = detailed ? Math.min(34, middle - 8) : 26;
  const plannedTop = detailed ? middle - boxHeight - 3 : middle - boxHeight / 2;
  const workedTop = detailed ? middle + 3 : plannedTop;
  const snap = snapFor(scale, width);
  const ends = task ? [
    ...(start && start >= scale.days[0] && start < scale.end ? [{ end: 'start' as const, x: position(scale, start), when: formatDueDate(task.startDate!, task.startTime) }] : []),
    ...(deadline && deadline > scale.days[0] && deadline <= scale.end ? [{ end: 'due' as const, x: task.dueTime ? position(scale, deadline) : deadlineX(scale, deadline), when: formatDueDate(task.dueDate!, task.dueTime) }] : []),
  ] : [];

  return (
    <div className={labelled}>
      <button
        onClick={() => task && onOpenTask(task)}
        disabled={!task}
        title={task && 'Edit task and dates'}
        className={`group self-center min-w-0 max-w-full pr-3 pt-1 md:pt-0 text-left ${indented ? 'pl-4' : detailed ? '' : 'pl-2'} ${task ? 'hover:text-white' : ''}`}
      >
        <span className="flex items-center gap-2">
          <span title={row.title} className={`truncate ${detailed ? 'font-semibold' : 'text-sm'} text-neutral-100 ${isDone ? 'line-through opacity-60' : ''}`}>{row.title}</span>
          {task && <Pencil size={12} aria-hidden="true" className="shrink-0 text-neutral-500 group-hover:text-neutral-200" />}
        </span>
        {detailed && (
          <span className="flex gap-2 text-sm text-neutral-400">
            <span className="truncate">{goal}</span>
            {due && <span className="shrink-0 text-neutral-300">{due}</span>}
          </span>
        )}
      </button>
      <Track taskId={isDone || !task ? undefined : row.id} workedTaskId={detailed ? task?.id : undefined} height={height} onDrag={onDrag} onClickTime={onClickTime}>
        {/* From the start to the deadline. Without an end on a side, the line goes on. */}
        {(start || deadline || detailed) && (
          <Span scale={scale} from={start ?? scale.days[0]} to={deadline ?? scale.end} className={`border-t-2 ${start || deadline ? 'border-neutral-200' : 'border-neutral-700'}`} style={{ top: middle - 1 }} />
        )}
        {deadline && lateUntil && <Span scale={scale} from={deadline} to={lateUntil} className="border-t-2 border-dashed border-red-500" style={{ top: middle - 1 }} />}

        {row.blocks.map(block => {
          const [from, to] = drawnSpan(block.time);
          const isPast = !detailed && to <= now;
          const key = entryKey(block);
          const isDragged = !!preview && 'block' in preview.drag && entryKey(preview.drag.block) === key;
          const boxWidth = width * (position(scale, to) - position(scale, from));
          const label = block.note ? boxWidth >= 40 && block.note : detailed && boxWidth >= 125 && timeWords(block.time);
          return (
            <Span key={key} scale={scale} from={from} to={to} className="min-w-2" style={{ top: plannedTop, height: boxHeight }}>
              <button
                onPointerDown={e => { if (isSaved(block)) onDrag(e, { kind: 'move', block }); }}
                onClick={e => { e.stopPropagation(); if (isSaved(block)) onOpenBlock(block); }}
                aria-label={`${row.title}, planned ${dayWords(block.time)}, ${timeWords(block.time)}${block.note ? `, ${block.note}` : ''}`}
                title={[row.title, timeWords(block.time), block.note].filter(Boolean).join(', ')}
                className={`block w-full h-full px-1 truncate text-xs rounded border-dashed border cursor-grab touch-none transition-colors ${
                  isPast ? 'border-blue-400/50 bg-background hover:bg-blue-950' : 'border-blue-400 bg-blue-950 hover:bg-blue-900 text-blue-100'
                } ${block.time.kind === 'loose' ? 'opacity-60' : ''} ${isDragged ? 'opacity-40' : ''}`}
              >
                {label}
              </button>
              {snap !== null && block.time.kind === 'fixed' && isSaved(block) && boxWidth >= 20 && (
                <span onPointerDown={e => onDrag(e, { kind: 'resize', block })} onClick={e => e.stopPropagation()} className="absolute inset-y-0 right-0 w-2 cursor-ew-resize touch-none" />
              )}
            </Span>
          );
        })}

        {/* With hours, a box is as high as the share of its time that counts, and a pause is a thin line. */}
        {detailed && row.sessions.map(session => (
          <Span key={session.id} scale={scale} from={new Date(session.start)} to={session.end ? new Date(session.end) : now} className="border-t-2 border-blue-600/60 pointer-events-none" style={{ top: workedTop }} />
        ))}
        {worked.map(({ session, start: from, end: to, late, share }) => (
          <Span
            key={`${session.id} ${from.getTime()}`}
            scale={scale} from={from} to={to}
            className={`min-w-1 pointer-events-none ${!detailed ? '' : share === 1 ? 'rounded' : 'rounded-b'} ${late ? 'bg-red-600' : 'bg-blue-600'}`}
            style={{ top: workedTop, height: detailed ? Math.max(5, boxHeight * share) : boxHeight }}
          />
        ))}
        {row.sessions.map(session => {
          const words = `worked ${workedWords(session, now)}`;
          return (
            <Span key={session.id} scale={scale} from={new Date(session.start)} to={session.end ? new Date(session.end) : now} className={`min-w-2 ${detailed ? '' : 'pointer-events-none'}`} style={{ top: workedTop, height: boxHeight }}>
              {detailed ? (
                <button
                  onPointerDown={e => e.stopPropagation()}
                  onClick={e => { e.stopPropagation(); onOpenWork(session, row.title); }}
                  aria-label={`${row.title}, ${words}`}
                  title={`${row.title}, ${words}`}
                  className="block w-full h-full rounded cursor-pointer hover:bg-white/15"
                />
              ) : <span className="sr-only">{words}</span>}
            </Span>
          );
        })}
        {task && ends.map(({ end, x, when }) => (
          <button
            key={end}
            onPointerDown={e => onDrag(e, { kind: end, task })}
            onClick={e => { e.stopPropagation(); onOpenTask(task); }}
            aria-label={`${row.title}, ${end === 'start' ? 'start' : 'deadline'} ${when}`}
            title={`${end === 'start' ? 'Start' : 'Deadline'}: ${when}. Drag to change it, with Shift for exact times.`}
            // Mostly beside the line, so that entries can still be reached.
            className={`group absolute w-4 touch-none ${end === 'start' ? '-translate-x-3' : '-translate-x-1'} cursor-ew-resize`}
            style={{ left: percent(x), top: middle - 14, height: 28 }}
          >
            <span className={`absolute inset-y-0 w-0.5 bg-neutral-200 group-hover:bg-blue-400 group-hover:w-1 ${end === 'start' ? 'left-3' : 'left-0.5'}`} />
          </button>
        ))}
        {over > 0 && lastWorked && position(scale, lastWorked.end) < 0.9 && (
          <span className="absolute flex items-center pl-3 text-sm text-neutral-300 whitespace-nowrap" style={{ left: percent(position(scale, lastWorked.end)), top: workedTop, height: boxHeight }}>
            +{durationText(over)}
          </span>
        )}
      </Track>
    </div>
  );
};

/** A deadline is at the end of its day, not at the start of the next. */
const deadlineX = (scale: Scale, deadline: Date) =>
  Math.round(position(scale, deadline) * scale.days.length) / scale.days.length;

function workedWords(session: WorkSession, now: Date): string {
  const start = new Date(session.start);
  const end = session.end ? new Date(session.end) : now;
  const split = isSplit(session) ? `, ${durationText(countedMinutes(session))} counted` : '';
  const day = dateText(start) === dateText(end) ? '' : `${end.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })}, `;
  return `${start.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })}, ${clock(start)} – ${session.end ? day + clock(end) : 'now'}${split}`;
}
