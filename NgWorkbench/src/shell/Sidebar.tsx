import { useEffect, useState } from 'react';
import { studios } from '../studios/manifest';
import { useWorkspace } from '../workspace/context';
import { command } from '../core-api/client';
import type { AppInfo } from '../core-api/types';

export function Sidebar() {
  const { activeStudio, setActiveStudio } = useWorkspace();
  const [version, setVersion] = useState('');

  useEffect(() => {
    command<AppInfo>('app_info')
      .then((info) => setVersion(info.version))
      .catch(() => setVersion(''));
  }, []);

  return (
    <nav className="sidebar" aria-label="Studios">
      <div className="sidebar__brand">NgWorkbench</div>
      <ul className="sidebar__nav">
        {studios.list().map((studio) => (
          <li key={studio.id}>
            <button
              type="button"
              className="sidebar__item"
              aria-current={activeStudio === studio.id ? 'page' : undefined}
              onClick={() => setActiveStudio(studio.id)}
            >
              {studio.navLabel}
            </button>
          </li>
        ))}
      </ul>
      <div className="sidebar__footer">{version ? `v${version}` : ''}</div>
    </nav>
  );
}