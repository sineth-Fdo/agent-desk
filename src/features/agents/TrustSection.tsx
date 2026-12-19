import { useRef, useState } from 'react';

import { Button } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { combineQueries, LoadState } from '../../components/LoadState';
import type { ProjectConfiguration } from '../../types/generated/ProjectConfiguration';
import type { ProjectProgram } from '../../types/generated/ProjectProgram';
import { useSetTrust, useTrust } from './useAgents';

const isEmpty = (found: ProjectConfiguration) =>
  Object.values(found).every((items) => items.length === 0);

/** Whether agents use the project's own Claude settings. The user decides that here. */
export function TrustSection({ projectId }: { projectId: string }) {
  const trust = useTrust(projectId);
  const set = useSetTrust(projectId);
  const [reviewing, setReviewing] = useState(false);
  const button = useRef<HTMLButtonElement>(null);

  if (!trust.data) {
    return (
      <LoadState
        title="The project’s agent settings could not be read"
        {...combineQueries(trust)}
      />
    );
  }
  const { trusted, configuration } = trust.data;
  const change = (trusted: boolean) =>
    set.mutate(trusted, {
      onSuccess: () => {
        setReviewing(false);
        button.current?.focus();
      },
    });

  return (
    <section aria-labelledby="trust-heading" className="max-w-3xl">
      <h3 id="trust-heading" className="text-muted mb-1 text-xs">
        The project’s own agent settings
      </h3>
      <div className="border-line bg-panel rounded-md border px-4 py-3">
        <div className="flex items-center gap-4">
          <p className="min-w-0 flex-1">
            {trusted ? (
              <>
                <span className="text-accent">Trusted.</span> Agents use the project’s instructions,
                and its hooks and servers run without asking.
              </>
            ) : isEmpty(configuration) ? (
              <span className="text-muted">
                None were found. If some are added later, agents ignore them until you trust the
                project.
              </span>
            ) : (
              <>
                <span className="font-medium">Not trusted.</span> Agents ignore the project’s
                instructions, skills, hooks and servers for Claude Code.
              </>
            )}
          </p>
          {trusted ? (
            <Button ref={button} busy={set.isPending} onClick={() => change(false)}>
              Withdraw trust
            </Button>
          ) : (
            !isEmpty(configuration) && (
              <Button ref={button} busy={reviewing} onClick={() => setReviewing(true)}>
                Review…
              </Button>
            )
          )}
        </div>
        {(trusted || reviewing) && <Configuration found={configuration} />}
        {reviewing && !trusted && (
          <div className="mt-3">
            <p className="max-w-prose">
              Trust this project only if you trust everyone who can change its files. Its hooks and
              servers run programs with your rights, and a hook can approve what an agent wants to
              do. This also counts for changes that arrive later, for example with a pull.
            </p>
            <div className="mt-3 flex gap-2">
              <Button variant="danger" busy={set.isPending} onClick={() => change(true)}>
                Trust this project
              </Button>
              <Button
                autoFocus
                onClick={() => {
                  setReviewing(false);
                  button.current?.focus();
                }}
              >
                Cancel
              </Button>
            </div>
          </div>
        )}
        {set.error && (
          <div className="mt-3">
            <ErrorNotice title="The decision was not saved" error={set.error} />
          </div>
        )}
      </div>
    </section>
  );
}

function Configuration({ found }: { found: ProjectConfiguration }) {
  return (
    <div className="mt-3 flex flex-col gap-3">
      <Programs title="Hooks, which run by themselves" programs={found.hooks} />
      <Programs title="MCP servers, which start with each run" programs={found.servers} />
      <Names title="Other settings that matter" names={found.settings} />
      <Names title="Instructions and extensions" names={found.guidance} />
      <Names title="Could not be read. Look at these files yourself" names={found.unreadable} />
      {found.guidance.length > 0 && (
        <p className="text-muted text-xs">
          Skills, commands and subagents can contain hooks of their own, which are not listed here.
        </p>
      )}
    </div>
  );
}

function Programs({ title, programs }: { title: string; programs: ProjectProgram[] }) {
  if (programs.length === 0) return null;
  return (
    <div>
      <p className="text-muted text-xs">{title}:</p>
      <ul>
        {programs.map(({ name, command, file }, index) => (
          <li key={index} className="wrap-anywhere">
            {name}: <code className="font-mono text-[13px] select-text">{command}</code>{' '}
            <span className="text-muted text-xs">in {file}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Names({ title, names }: { title: string; names: string[] }) {
  if (names.length === 0) return null;
  return (
    <div>
      <p className="text-muted text-xs">{title}:</p>
      <p className="font-mono text-[13px] wrap-anywhere select-text">{names.join(', ')}</p>
    </div>
  );
}
