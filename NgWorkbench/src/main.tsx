import React from 'react';
import ReactDOM from 'react-dom/client';
import './design/tokens.css';
import './design/shell.css';
import './studios';
import { App } from './shell/App';
import { WorkspaceProvider } from './workspace/context';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <WorkspaceProvider>
      <App />
    </WorkspaceProvider>
  </React.StrictMode>,
);