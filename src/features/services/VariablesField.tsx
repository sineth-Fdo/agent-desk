import { useRef } from 'react';

import { Button } from '../../components/Button';
import { Select, TextField } from '../../components/fields';
import type { EnvSource } from '../../types/generated/EnvSource';
import type { EnvVariable } from '../../types/generated/EnvVariable';

interface Props {
  variables: EnvVariable[];
  onChange: (variables: EnvVariable[]) => void;
}

export function VariablesField({ variables, onChange }: Props) {
  const addButton = useRef<HTMLButtonElement>(null);
  const change = (index: number, changes: Partial<EnvVariable>) =>
    onChange(variables.map((old, position) => (position === index ? { ...old, ...changes } : old)));

  return (
    <fieldset className="min-w-0">
      <legend className="text-muted mb-1 text-xs">Variables</legend>
      <p className="mb-2">
        Values are stored without encryption. For a secret, choose “Copy from my environment” and
        enter the name of a variable that your login shell sets.
      </p>
      <ul className="flex flex-col gap-2">
        {variables.map((variable, index) => (
          // Rows have no identity of their own. All their content comes from `variables`.
          <li key={index} className="flex items-end gap-2">
            <TextField
              label="Name"
              spellCheck={false}
              autoFocus={variable.name === '' && variable.value === ''}
              value={variable.name}
              onChange={(event) => change(index, { name: event.target.value })}
            />
            <div className="w-52 shrink-0">
              <Select
                label="Source"
                value={variable.source}
                onChange={(event) => change(index, { source: event.target.value as EnvSource })}
              >
                <option value="literal">Value</option>
                <option value="inherit">Copy from my environment</option>
              </Select>
            </div>
            <TextField
              label={variable.source === 'literal' ? 'Value' : 'Variable to copy'}
              spellCheck={false}
              value={variable.value}
              onChange={(event) => change(index, { value: event.target.value })}
            />
            <Button
              aria-label={`Remove variable ${variable.name}`}
              onClick={() => {
                onChange(variables.filter((_, position) => position !== index));
                addButton.current?.focus();
              }}
            >
              Remove
            </Button>
          </li>
        ))}
      </ul>
      <div className="mt-2">
        <Button
          ref={addButton}
          onClick={() => onChange([...variables, { name: '', source: 'literal', value: '' }])}
        >
          Add variable
        </Button>
      </div>
    </fieldset>
  );
}
