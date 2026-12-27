import { expect, it } from 'vitest';
import type { Project } from '../errors/types';
import { projectChanges, projectForm } from './project-form';

const saved = {
  id: 3,
  name: 'shop',
  address: 'shop.example.com',
  daily_item_cap: 5,
  daily_new_issue_cap: 6,
  max_issues: 7,
  alert_environments: ['production', 'qa'],
} as Project;

it('sends only what was edited', () => {
  const form = projectForm(saved);
  expect(projectChanges(form, saved)).toEqual({});
  expect(projectChanges({ ...form, name: 'Shop', address: '' }, saved)).toEqual({ name: 'Shop', address: '' });
  expect(projectChanges({ ...form, max_issues: 8, environments: ' live,production ,,live' }, saved)).toEqual({
    max_issues: 8,
    alert_environments: ['live', 'production'],
  });
  expect(projectChanges({ ...form, environments: '' }, saved)).toEqual({ alert_environments: [] });
});
