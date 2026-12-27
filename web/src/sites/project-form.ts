import type { Project } from '../errors/types';

/** The names in a text field, separated by commas. */
export function environmentNames(text: string): string[] {
  const names = text.split(',').map((name) => name.trim());

  return [...new Set(names.filter(Boolean))];
}

export function projectForm(project: Project) {
  const { name, address, daily_item_cap, daily_new_issue_cap, max_issues, alert_environments } = project;

  return {
    name,
    address,
    daily_item_cap,
    daily_new_issue_cap,
    max_issues,
    environments: alert_environments.join(', '),
  };
}

/** Only what was edited, because another tab may have changed the rest. */
export function projectChanges(form: ReturnType<typeof projectForm>, saved: Project): Partial<Project> {
  const before = projectForm(saved);
  const { environments, ...fields } = form;
  const changes: Partial<Project> = Object.fromEntries(
    Object.entries(fields).filter(([key, value]) => value !== before[key as keyof typeof before]),
  );

  if (environments !== before.environments) {
    changes.alert_environments = environmentNames(environments);
  }

  return changes;
}
