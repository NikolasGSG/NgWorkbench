import type { ComponentType } from 'react';
import { studios } from './manifest';
import PlanStudio from './plan';
import CreateStudio from './create';
import ResearchStudio from './research';
import BuildStudio from './build';
import OperateStudio from './operate';
import DeliverStudio from './deliver';

// Studio registration is centralized here; studios never import each other
// (P-02 / D-027). The shell reads the registry and this component map.
const definitions = [
  { id: 'plan', title: 'Plan', navLabel: 'Plan', order: 1, Component: PlanStudio },
  { id: 'create', title: 'Create', navLabel: 'Create', order: 2, Component: CreateStudio },
  { id: 'research', title: 'Research', navLabel: 'Research', order: 3, Component: ResearchStudio },
  { id: 'build', title: 'Build', navLabel: 'Build', order: 4, Component: BuildStudio },
  { id: 'operate', title: 'Operate', navLabel: 'Operate', order: 5, Component: OperateStudio },
  { id: 'deliver', title: 'Deliver', navLabel: 'Deliver', order: 6, Component: DeliverStudio },
];

for (const def of definitions) {
  studios.register({
    id: def.id,
    title: def.title,
    navLabel: def.navLabel,
    order: def.order,
  });
}

export const studioComponents: Record<string, ComponentType> = Object.fromEntries(
  definitions.map((def) => [def.id, def.Component]),
);