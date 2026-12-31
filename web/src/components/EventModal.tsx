'use client';

import React, { useState } from 'react';
import type { CalendarEvent } from '@/types';
import { eventTitle, eventWords } from '@/lib/calendar';
import { useCalendar } from '@/store/useCalendar';
import { useStore } from '@/store/useStore';
import { Choices } from './Choices';
import { Modal, primaryButtonClass } from './Modal';

/** An event from Google Calendar. It can only be changed there, but it can focus swimlanes here. */
export const EventModal: React.FC<{ event: CalendarEvent; onClose: () => void }> = ({ event, onClose }) => {
  const { setEventLanes } = useCalendar();
  const { contexts } = useStore();
  // Null until the user changes them.
  const [chosenLanes, setChosenLanes] = useState<string[] | null>(null);

  return (
    <Modal title={eventTitle(event)} onClose={onClose}>
      <div className="space-y-2 text-sm">
        <p className="text-neutral-200">{eventWords(event)}</p>
        <p className="text-neutral-400 break-words">From the Google calendar {event.calendarId}. Change it in Google Calendar.</p>
      </div>
      {/* The server finds the events by their title. */}
      {!event.allDay && event.title.trim() && contexts.length > 0 && (
        <div>
          <p className="mb-1 text-xs font-medium text-neutral-500 uppercase">Swimlanes to focus</p>
          <Choices label="Swimlanes to focus" options={contexts} chosen={chosenLanes ?? event.contextIds ?? []} onChange={setChosenLanes} />
          <p className="mt-1 text-xs text-neutral-500">
            For every event named “{event.title.trim()}” in this calendar. While one runs, the board folds the other swimlanes. Google Calendar doesn&apos;t change.
          </p>
          <div className="flex justify-end mt-3">
            <button
              onClick={() => { if (chosenLanes) setEventLanes(event, chosenLanes); onClose(); }}
              disabled={!chosenLanes}
              className={primaryButtonClass}
            >
              Save
            </button>
          </div>
        </div>
      )}
    </Modal>
  );
};
