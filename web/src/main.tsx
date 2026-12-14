import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings, loadPhrases, withPhrases } from '@kition/sdk/editor'
import '@kition/sdk/editor/styles.css'
import './app.css'
import { App } from './App'
import { CATALOGS, PHRASES } from './strings'
import manifest from '../../kit.json'
import './commandIcons'

const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

// Upstream's translations of its English labels and command titles, and this editor's own.
const UPSTREAM = import.meta.glob('./i18n/upstream/*.rs', { query: '?raw', import: 'default' })

// The SDK negotiates host comments only when the host explicitly opts in.
const kit = {
  id: 'kit.sheet', version: '0.2.2',
  capabilities: ['ai', 'replica', 'presence', 'history-authors'],
  hostComments: { reveal: true },
  brand: manifest.ui.brand, display: manifest.ui.display, exports: manifest.exports, exportData: manifest.agent.export.data, agent: manifest.agent,
}
void connectHost(kit).then(async (host) => {
  window.clearTimeout(alone)
  const phrase = withPhrases(await loadPhrases(UPSTREAM, host.init.locale), PHRASES, host.init.locale)
  // No StrictMode: its doubled effects would open the document twice, in two engine workers.
  root.render(<App host={host} phrase={phrase} />)
})
