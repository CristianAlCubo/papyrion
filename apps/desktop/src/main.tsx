import React from 'react';
import ReactDOM from 'react-dom/client';
import '@papyrion/ui/styles/fonts.css';
import '@papyrion/ui/styles/tokens.css';
import '@papyrion/ui/styles/base.css';
import '@papyrion/ui/styles/components.css';
import '@papyrion/ui/styles/reader.css';
import 'katex/dist/katex.min.css';
import './styles/app.css';
import { App } from './App';
import { usePreferencesStore } from './stores/usePreferencesStore';

// Apply the default theme before first paint; settings load will update it.
document.documentElement.dataset.theme = usePreferencesStore.getState().settings.theme;

const rootElement = document.getElementById('root');
if (rootElement) {
  ReactDOM.createRoot(rootElement).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}
