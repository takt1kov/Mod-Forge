import {
  HighlightStyle,
  StreamLanguage,
  syntaxHighlighting,
} from '@codemirror/language'
import { autocompletion, completeFromList } from '@codemirror/autocomplete'
import { EditorView } from '@codemirror/view'
import { tags } from '@lezer/highlight'

export const pdxLanguage = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null
    if (stream.match('#')) {
      stream.skipToEnd()
      return 'comment'
    }
    if (stream.match('"')) {
      while (!stream.eol()) {
        const ch = stream.next()
        if (ch === '"') break
      }
      return 'string'
    }
    if (stream.match(/^[{}]/)) return 'bracket'
    if (stream.match(/^(==|!=|<=|>=|=|<|>)/)) return 'operator'
    if (stream.match(/^-?\d+(?:\.\d+)*/)) return 'number'
    if (stream.match(/^@[A-Za-z0-9_.]+/)) return 'variableName'
    if (stream.match(/^(yes|no)\b/)) return 'atom'
    if (stream.match(/^[^\s{}#=<>!"]+/)) return 'propertyName'
    stream.next()
    return null
  },
})

const pdxHighlight = HighlightStyle.define([
  { tag: tags.comment, color: '#6b7689', fontStyle: 'italic' },
  { tag: tags.string, color: '#9ecb7a' },
  { tag: tags.number, color: '#e0a458' },
  { tag: tags.operator, color: '#c792ea' },
  { tag: tags.bracket, color: '#8f9bb3' },
  { tag: tags.propertyName, color: '#8fc7f0' },
  { tag: tags.atom, color: '#e07070' },
  { tag: tags.variableName, color: '#d9a6e0' },
  { tag: tags.invalid, color: '#ff8080' },
])

const keywords = [
  'yes',
  'no',
  'focus_tree',
  'focus',
  'country_event',
  'news_event',
  'state',
  'add_namespace',
  'option',
  'trigger',
  'effect',
  'completion_reward',
  'available',
  'prerequisite',
  'mutually_exclusive',
  'ai_will_do',
  'factor',
  'modifier',
  'add',
  'tag',
  'id',
  'icon',
  'x',
  'y',
  'cost',
  'relative_position_id',
  'is_triggered_only',
  'immediate',
  'after',
  'picture',
  'title',
  'desc',
  'name',
  'provinces',
  'history',
  'owner',
  'controller',
  'manpower',
  'state_category',
  'buildings',
  'resources',
  'victory_points',
  'add_political_power',
  'add_building_construction',
]

export const pdxTheme = EditorView.theme(
  {
    '&': {
      backgroundColor: '#101218',
      color: '#e7eaf0',
      fontSize: '13px',
      height: '100%',
    },
    '.cm-scroller': {
      fontFamily: "'Cascadia Mono', Consolas, 'Courier New', monospace",
      lineHeight: '1.55',
    },
    '.cm-content': { padding: '12px 0' },
    '.cm-gutters': {
      backgroundColor: '#141821',
      color: '#5c6678',
      borderRight: '1px solid #272d38',
    },
    '.cm-activeLine': { backgroundColor: 'rgba(255, 255, 255, 0.03)' },
    '.cm-activeLineGutter': {
      backgroundColor: 'rgba(255, 255, 255, 0.04)',
      color: '#aab4c6',
    },
    '.cm-selectionBackground, ::selection': {
      backgroundColor: 'rgba(207, 83, 80, 0.28) !important',
    },
    '.cm-cursor': { borderLeftColor: '#e7eaf0' },
    '.cm-tooltip': {
      backgroundColor: '#1d222b',
      border: '1px solid #272d38',
    },
    '.cm-tooltip-autocomplete > ul > li[aria-selected]': {
      backgroundColor: 'rgba(207, 83, 80, 0.25)',
      color: '#ffffff',
    },
    '&.cm-focused': { outline: 'none' },
  },
  { dark: true },
)

export const pdxExtensions = [
  pdxLanguage,
  syntaxHighlighting(pdxHighlight),
  autocompletion({
    override: [completeFromList(keywords.map((label) => ({ label, type: 'keyword' })))],
  }),
  pdxTheme,
]
