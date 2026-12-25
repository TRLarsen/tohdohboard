'use client';

import React from 'react';
import type { CalendarEvent } from '@/types';
import { eventTitle, eventWords } from '@/lib/calendar';
import { Modal } from './Modal';

/** An event from Google Calendar. It can only be changed there. */
export const EventModal: React.FC<{ event: CalendarEvent; onClose: () => void }> = ({ event, onClose }) => (
  <Modal title={eventTitle(event)} onClose={onClose}>
    <div className="space-y-2 text-sm">
      <p className="text-neutral-200">{eventWords(event)}</p>
      <p className="text-neutral-400 break-words">From the Google calendar {event.calendarId}. Change it in Google Calendar.</p>
    </div>
  </Modal>
);
