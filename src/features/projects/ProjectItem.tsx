import { useEffect, useId, useRef, useState, type SyntheticEvent } from 'react';

import { Button } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import type { Project } from '../../types/generated/Project';
import { useRemoveProject, useRenameProject } from './useProjects';

type Mode = 'view' | 'rename' | 'remove';

interface Props {
  project: Project;
  onRemoved: () => void;
}

export function ProjectItem({ project, onRemoved }: Props) {
  const [mode, setMode] = useState<Mode>('view');
  const renameButton = useRef<HTMLButtonElement>(null);
  const removeButton = useRef<HTMLButtonElement>(null);
  const previousMode = useRef<Mode>('view');

  // Closing a form returns keyboard focus to the button that opened it.
  useEffect(() => {
    if (mode === 'view') {
      if (previousMode.current === 'rename') renameButton.current?.focus();
      if (previousMode.current === 'remove') removeButton.current?.focus();
    }
    previousMode.current = mode;
  }, [mode]);

  const close = () => setMode('view');

  return (
    <li aria-label={project.name} className="px-4 py-3">
      {mode === 'rename' ? (
        <RenameForm project={project} onClose={close} />
      ) : (
        <div className="flex items-center gap-4">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
              <h2 className="font-medium wrap-anywhere">{project.name}</h2>
              <Status project={project} />
              {project.technologies.length > 0 && (
                <span className="text-muted text-xs">{project.technologies.join(', ')}</span>
              )}
            </div>
            <p className="text-muted mt-0.5 font-mono text-[13px] break-all select-text">
              {project.path}
            </p>
          </div>
          {mode === 'view' && (
            <div className="flex gap-2">
              <Button ref={renameButton} onClick={() => setMode('rename')}>
                Rename
              </Button>
              <Button ref={removeButton} onClick={() => setMode('remove')}>
                Remove
              </Button>
            </div>
          )}
        </div>
      )}
      {mode === 'remove' && (
        <RemoveConfirmation project={project} onClose={close} onRemoved={onRemoved} />
      )}
    </li>
  );
}

function Status({ project }: { project: Project }) {
  if (project.status === 'missing') {
    return <span className="text-danger text-xs">Directory not found</span>;
  }
  if (project.status === 'inaccessible') {
    return <span className="text-danger text-xs">Directory cannot be read</span>;
  }
  if (project.gitRoot === null) {
    return <span className="text-muted text-xs">No Git repository</span>;
  }
  return (
    <span className="text-accent text-xs wrap-anywhere">
      {project.gitRoot === project.path ? 'Git' : `Part of Git repository ${project.gitRoot}`}
    </span>
  );
}

interface FormProps {
  project: Project;
  onClose: () => void;
}

function RenameForm({ project, onClose }: FormProps) {
  const [name, setName] = useState(project.name);
  const rename = useRenameProject();
  const inputId = useId();

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    if (name.trim() === project.name) onClose();
    else rename.mutate({ id: project.id, name }, { onSuccess: onClose });
  };

  return (
    <form
      onSubmit={submit}
      onKeyDown={(event) => {
        if (event.key === 'Escape') onClose();
      }}
    >
      <label htmlFor={inputId} className="text-muted mb-1 block text-xs">
        Project name
      </label>
      <div className="flex max-w-xl gap-2">
        <input
          id={inputId}
          autoFocus
          autoComplete="off"
          value={name}
          onFocus={(event) => event.target.select()}
          onChange={(event) => setName(event.target.value)}
          className="border-line bg-bg min-w-0 flex-1 rounded-md border px-3 py-1.5 select-text"
        />
        <Button type="submit" variant="primary" busy={rename.isPending}>
          Save
        </Button>
        <Button onClick={onClose}>Cancel</Button>
      </div>
      {rename.isError && (
        <div className="mt-3">
          <ErrorNotice title="The project was not renamed" error={rename.error} />
        </div>
      )}
    </form>
  );
}

function RemoveConfirmation({ project, onClose, onRemoved }: FormProps & Props) {
  const remove = useRemoveProject(onRemoved);
  const textId = useId();

  return (
    <div
      role="group"
      aria-labelledby={textId}
      className="mt-3"
      onKeyDown={(event) => {
        if (event.key === 'Escape') onClose();
      }}
    >
      <p id={textId} className="wrap-anywhere">
        Remove {project.name} from AgentDesk? The directory and its files stay on this computer. Add
        it again to restore it.
      </p>
      <div className="mt-2 flex gap-2">
        <Button
          variant="danger"
          busy={remove.isPending}
          onClick={() => remove.mutate(project.id)}
        >
          Remove project
        </Button>
        <Button autoFocus onClick={onClose}>
          Cancel
        </Button>
      </div>
      {remove.isError && (
        <div className="mt-3">
          <ErrorNotice title="The project was not removed" error={remove.error} />
        </div>
      )}
    </div>
  );
}
