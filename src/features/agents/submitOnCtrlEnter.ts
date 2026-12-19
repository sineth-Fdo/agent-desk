import type { KeyboardEvent } from 'react';

/** Enter alone begins a new line, as in every other text area of AgentDesk. */
export function submitOnCtrlEnter(event: KeyboardEvent<HTMLTextAreaElement>) {
  if (event.key === 'Enter' && event.ctrlKey && !event.nativeEvent.isComposing) {
    event.preventDefault();
    event.currentTarget.form?.requestSubmit();
  }
}
