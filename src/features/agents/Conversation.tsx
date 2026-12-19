import type { Activity } from '../../types/generated/Activity';
import type { AgentRun } from '../../types/generated/AgentRun';
import { formatTime } from '../../lib/time';
import type { RunActivity } from './useSessions';

interface Props {
  runs: AgentRun[];
  activity: RunActivity;
  /** Left out of the paths that the agent works with. */
  projectPath: string | undefined;
}

/** Prompts and answers, and what the agent did for the latest one. */
export function Conversation({ runs, activity, projectPath }: Props) {
  return (
    <ol aria-label="Conversation" className="flex flex-col gap-6">
      {runs.map((run) => (
        <li key={run.id} className="flex flex-col gap-3">
          <div className="border-line bg-raised rounded-md border px-4 py-3">
            <p className="text-muted mb-1 text-xs">You · {formatTime(run.startedAt)}</p>
            <p className="wrap-anywhere whitespace-pre-wrap select-text">{run.prompt}</p>
          </div>
          <Answer
            run={run}
            steps={activity.runId === run.id ? activity.steps : []}
            projectPath={projectPath}
          />
        </li>
      ))}
    </ol>
  );
}

interface AnswerProps {
  run: AgentRun;
  steps: Activity[];
  projectPath: string | undefined;
}

function Answer({ run, steps, projectPath }: AnswerProps) {
  const finished = new Map(
    steps.flatMap((step) => (step.kind === 'toolFinished' ? [[step.id, step.failed]] : [])),
  );
  // The last thing that the agent says is usually the result, too.
  const isSaid = steps.some((step) => step.kind === 'text' && step.text === run.result?.trim());
  return (
    <>
      {steps.map((step, index) => (
        <Step
          key={index}
          step={step}
          failed={step.kind === 'toolStarted' ? finished.get(step.id) : undefined}
          isOver={run.outcome !== null}
          projectPath={projectPath}
        />
      ))}
      {run.result && !isSaid && <Text text={run.result} />}
      {run.error && (
        <p className="text-danger wrap-anywhere whitespace-pre-wrap select-text">
          {run.error.message}
        </p>
      )}
      {run.outcome === 'stopped' && <p className="text-muted">Stopped.</p>}
    </>
  );
}

function Text({ text }: { text: string }) {
  return <p className="max-w-prose wrap-anywhere whitespace-pre-wrap select-text">{text}</p>;
}

interface StepProps {
  step: Activity;
  /** Whether a tool call failed. `undefined` while there is no result. */
  failed: boolean | undefined;
  isOver: boolean;
  projectPath: string | undefined;
}

function Step({ step, failed, isOver, projectPath }: StepProps) {
  switch (step.kind) {
    case 'text':
      return (
        <Indented parent={step.parent}>
          <Text text={step.text} />
        </Indented>
      );
    case 'notice':
      return <p className="text-muted">{step.text}</p>;
    case 'toolFinished':
      return null;
    case 'toolStarted':
      return (
        <Indented parent={step.parent}>
          <p className="text-muted flex gap-2 text-xs">
            <span className="shrink-0">{step.tool}</span>
            <span className="min-w-0 font-mono wrap-anywhere select-text">
              {projectPath ? step.summary.replaceAll(`${projectPath}/`, '') : step.summary}
            </span>
            {failed === true && <span className="text-danger shrink-0">failed</span>}
            {failed === undefined && !isOver && <span className="shrink-0">…</span>}
          </p>
        </Indented>
      );
  }
}

/** What a subagent does belongs to the tool call above it. */
function Indented({ parent, children }: { parent: string | null; children: React.ReactNode }) {
  return parent === null ? children : <div className="border-line border-l-2 pl-4">{children}</div>;
}
