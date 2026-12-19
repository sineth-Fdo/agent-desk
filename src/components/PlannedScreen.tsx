import { Screen } from './Screen';

/** Stands in for a module that has not been built yet. */
export function PlannedScreen(props: { title: string; purpose: string; phase: number }) {
  return (
    <Screen title={props.title}>
      <p className="text-muted max-w-prose">
        {props.purpose} Not available yet: planned for phase {props.phase}.
      </p>
    </Screen>
  );
}
