import type { PermissionMode } from '../../types/generated/PermissionMode';

export const permissionModes: Record<PermissionMode, { label: string; meaning: string }> = {
  default: {
    label: 'Ask',
    meaning: 'Asks before it changes a file or runs a command that can change something.',
  },
  acceptEdits: {
    label: 'Edit without asking',
    meaning: 'Changes files in the project without asking. Asks before most commands.',
  },
  plan: {
    label: 'Plan only',
    meaning: 'Reads the project and proposes a plan. Changes no files.',
  },
};
