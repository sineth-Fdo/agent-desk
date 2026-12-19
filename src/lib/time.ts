const format = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

/** `time` is in Unix milliseconds, as everywhere in AgentDesk. */
export const formatTime = (time: number) => format.format(time);
