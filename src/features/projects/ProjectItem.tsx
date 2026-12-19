import { useEffect, useRef, useState, type SyntheticEvent } from 'react';

import { Button } from '../../components/Button';
import { Confirmation } from '../../components/Confirmation';
import { ErrorNotice } from '../../components/ErrorNotice';
import { TextField } from '../../components/fields';
import type { Project } from '../../types/generated/Project';
import { ProjectInfo } from './ProjectInfo';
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
          <ProjectInfo project={project} link />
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

interface FormProps {
  project: Project;
  onClose: () => void;
}

function RenameForm({ project, onClose }: FormProps) {
  const [name, setName] = useState(project.name);
  const rename = useRenameProject();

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
      <div className="flex max-w-xl items-end gap-2">
        <TextField
          label="Project name"
          autoFocus
          value={name}
          onFocus={(event) => event.target.select()}
          onChange={(event) => setName(event.target.value)}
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
  return (
    <div className="mt-3">
      <Confirmation
        confirmLabel="Remove project"
        errorTitle="The project was not removed"
        error={remove.error}
        busy={remove.isPending}
        onConfirm={() => remove.mutate(project.id)}
        onCancel={onClose}
      >
        Remove {project.name} from AgentDesk and its workspaces? The directory and its files stay on
        this computer. Add it again to restore it.
      </Confirmation>
    </div>
  );
}
