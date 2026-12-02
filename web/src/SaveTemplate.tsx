import { useEffect, useRef, useState } from 'react'
import { Button, Modal, ModalBody, ModalContent, ModalFooter, ModalHeader, ModalTitle, TextInput, toast, useKitEditor } from '@kition/sdk/editor'
import { cleanName, MAX_NAME, saveTemplate } from './exportFile'
import { backToGrid } from './sheet'

/** Opens File › Save as Template's naming window. */
let opener: (() => void) | null = null
export const openSaveTemplate = () => opener?.()

/**
 * File › Save as Template (保存为模板): names the template and writes it as an .xltx beside the
 * workbook (`exportFile.ts`): the workbook's name to start with, selected so typing replaces it;
 * OK is off while the name is empty or only spaces; Escape, the corner's close and 取消 save
 * nothing. Hidden where the host withholds exporting.
 */
export function SaveTemplateDialog() {
  const { t, phrase: p, host, session } = useKitEditor()
  const [open, setOpen] = useState(false)
  const [name, setName] = useState('')
  const field = useRef<HTMLInputElement>(null)
  const own = host.init.document.name || host.init.document.path.slice(host.init.document.path.lastIndexOf('/') + 1)
  useEffect(() => {
    opener = () => {
      if (!host.permissions.export || !session.doc) return
      setName(own.replace(/\.[^.]+$/, ''))
      setOpen(true)
    }
    return () => {
      opener = null
    }
  }, [host.permissions.export, own, session.doc])
  useEffect(() => {
    if (!open) return
    field.current?.focus()
    field.current?.select()
  }, [open])
  if (!open) return null
  const clean = cleanName(name)
  const cancel = () => setOpen(false)
  const save = () => {
    const doc = session.doc
    if (!clean || !doc) return
    setOpen(false)
    saveTemplate((id, params) => doc.execute(id, params), host, clean)
      .then((written) => toast('success', t('templateSaved'), written))
      .catch((error: unknown) => toast('error', t('templateFailed'), p(error instanceof Error ? error.message : String(error))))
  }
  return (
    <Modal open onOpenChange={(next) => (next ? undefined : cancel())}>
      <ModalContent
        size="sm"
        dismissible={false}
        aria-describedby={undefined}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          backToGrid()
        }}
        data-testid="sheet-template-dialog"
      >
        <ModalHeader>
          <ModalTitle>{t('templateTitle')}</ModalTitle>
        </ModalHeader>
        <ModalBody>
          <label className="sheet-template-field">
            <span>{t('templateName')}</span>
            <TextInput
              ref={field}
              value={name}
              maxLength={MAX_NAME + 20}
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter') {
                  event.preventDefault()
                  save()
                }
              }}
              data-testid="sheet-template-name"
            />
          </label>
          {clean ? null : (
            <p className="sheet-template-hint" role="alert" data-testid="sheet-template-required">
              {t('templateNameRequired')}
            </p>
          )}
        </ModalBody>
        <ModalFooter className="sheet-dialog-actions">
          <Button variant="secondary" onClick={cancel} data-testid="sheet-template-cancel">
            {t('cancel')}
          </Button>
          <Button variant="primary" disabled={!clean} onClick={save} data-testid="sheet-template-ok">
            {t('ok')}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  )
}
