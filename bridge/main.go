package main

import (
	"bufio"
	"context"
	"database/sql"
	"encoding/base64"
	"encoding/json"
	"flag"
	"fmt"
	"mime"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"

	_ "github.com/mattn/go-sqlite3"
	qrcode "github.com/skip2/go-qrcode"
	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waCompanionReg"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/store"
	"go.mau.fi/whatsmeow/store/sqlstore"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	waLog "go.mau.fi/whatsmeow/util/log"
	"google.golang.org/protobuf/proto"
)

type AccountStatusDTO struct {
	State string `json:"state"` // none, connecting, qr, pair_code, need_code, need_password, online, offline
	Label string `json:"label,omitempty"`
	Phone string `json:"phone,omitempty"`
	Code  string `json:"code,omitempty"`
}

// Outgoing JSON events (Bridge -> Rust TUI)
type Event struct {
	Type        string            `json:"type"`
	State       string            `json:"state,omitempty"`
	Phone       string            `json:"phone,omitempty"`
	Name        string            `json:"name,omitempty"`
	Code        string            `json:"code,omitempty"`
	Rows        []string          `json:"rows,omitempty"`
	Chats       []ChatDTO         `json:"chats,omitempty"`
	ChatJID     string            `json:"chat_jid,omitempty"`
	Messages    []MessageDTO      `json:"messages,omitempty"`
	Msg         *MessageDTO       `json:"msg,omitempty"`
	MsgIDs      []string          `json:"msg_ids,omitempty"`
	Read        bool              `json:"read,omitempty"`
	Online      bool              `json:"online,omitempty"`
	LastSeen    int64             `json:"last_seen,omitempty"`
	SenderName  string            `json:"sender_name,omitempty"`
	TypingState string            `json:"typing_state,omitempty"`
	MsgID       string            `json:"msg_id,omitempty"`
	Path        string            `json:"path,omitempty"`
	DurationSec int               `json:"duration_sec,omitempty"`
	Message     string            `json:"message,omitempty"`
	WA          *AccountStatusDTO `json:"wa,omitempty"`
	TG          *AccountStatusDTO `json:"tg,omitempty"`
}

type ChatDTO struct {
	JID          string `json:"jid"`
	Platform     string `json:"platform"` // whatsapp | telegram
	Name         string `json:"name"`
	IsGroup      bool   `json:"is_group"`
	IsPinned     bool   `json:"is_pinned"`
	IsMuted      bool   `json:"is_muted"`
	IsArchived   bool   `json:"is_archived"`
	Unread       int    `json:"unread"`
	LastTS       int64  `json:"last_ts"`
	LastPreview  string `json:"last_preview"`
	LastOutgoing bool   `json:"last_outgoing"`
	LastRead     bool   `json:"last_read"`
	Online       bool   `json:"online"`
	LastSeen     int64  `json:"last_seen"`
	Typing       string `json:"typing"`
}

type ReactionDTO struct {
	Emoji string `json:"emoji"`
	Count int    `json:"count"`
	Mine  bool   `json:"mine"`
}

type MediaDTO struct {
	Kind        string `json:"kind"` // audio, image, sticker, video, ptv, document
	Mime        string `json:"mime"`
	Filename    string `json:"filename"`
	DurationSec int    `json:"duration_sec"`
	Waveform    []int  `json:"waveform,omitempty"`
	Path        string `json:"path"`
	Downloaded  bool   `json:"downloaded"`
	Downloading bool   `json:"downloading"`
	SizeBytes   int64  `json:"size_bytes"`
}

type MessageDTO struct {
	ID           string        `json:"id"`
	ChatJID      string        `json:"chat_jid"`
	SenderJID    string        `json:"sender_jid"`
	SenderName   string        `json:"sender_name"`
	Text         string        `json:"text"`
	Timestamp    int64         `json:"timestamp"`
	Outgoing     bool          `json:"outgoing"`
	Read         bool          `json:"read"`
	Delivered    bool          `json:"delivered"`
	Edited       bool          `json:"edited"`
	QuotedID     string        `json:"quoted_id,omitempty"`
	QuotedSender string        `json:"quoted_sender,omitempty"`
	QuotedText   string        `json:"quoted_text,omitempty"`
	Reactions    []ReactionDTO `json:"reactions,omitempty"`
	Media        *MediaDTO     `json:"media,omitempty"`
}

type MediaMeta struct {
	DirectPath    string `json:"direct_path,omitempty"`
	URL           string `json:"url,omitempty"`
	MediaKey      string `json:"media_key,omitempty"`
	FileEncSHA256 string `json:"file_enc_sha256,omitempty"`
	FileSHA256    string `json:"file_sha256,omitempty"`
	MediaType     string `json:"media_type,omitempty"`
	Mime          string `json:"mime"`
	Filename      string `json:"filename"`
	Kind          string `json:"kind"`
	DurationSec   int    `json:"duration_sec"`
	Waveform      []int  `json:"waveform,omitempty"`
	SizeBytes     int64  `json:"size_bytes"`
	// Telegram media locators
	TgPhotoID    int64  `json:"tg_photo_id,omitempty"`
	TgPhotoHash  int64  `json:"tg_photo_hash,omitempty"`
	TgPhotoRef   string `json:"tg_photo_ref,omitempty"`
	TgPhotoThumb string `json:"tg_photo_thumb,omitempty"`
	TgDocID      int64  `json:"tg_doc_id,omitempty"`
	TgDocHash    int64  `json:"tg_doc_hash,omitempty"`
	TgDocRef     string `json:"tg_doc_ref,omitempty"`
}

// Incoming JSON commands (Rust TUI -> Bridge)
type Command struct {
	Cmd         string   `json:"cmd"`
	ChatJID     string   `json:"chat_jid"`
	MsgID       string   `json:"msg_id"`
	MsgIDs      []string `json:"msg_ids"`
	Limit       int      `json:"limit"`
	Text        string   `json:"text"`
	QuotedID    string   `json:"quoted_id"`
	Path        string   `json:"path"`
	Kind        string   `json:"kind"`
	Caption     string   `json:"caption"`
	DurationSec int      `json:"duration_sec"`
	Emoji       string   `json:"emoji"`
	State       string   `json:"state"`
	Phone       string   `json:"phone"`
	Archived    bool     `json:"archived"`
	APIID       int      `json:"api_id"`
	APIHash     string   `json:"api_hash"`
	Code        string   `json:"code"`
	Password    string   `json:"password"`
}

type Bridge struct {
	dataDir     string
	mediaDir    string
	db          *sql.DB
	waContainer *sqlstore.Container
	client      *whatsmeow.Client
	tg          *TelegramManager
	outMu       sync.Mutex
	outEnc      *json.Encoder

	stateMu     sync.RWMutex
	waState     string
	waLabel     string
	waPhone     string
	waCode      string
	waQRRunning bool
	contacts    map[string]string
	groups      map[string]string
	presences   map[string]presenceInfo
	typing      map[string]string
	subscribed  map[string]bool
	downloading map[string]bool
	activeChat  string
	chatListSeq int64
}

type presenceInfo struct {
	Online   bool
	LastSeen int64
}

func (b *Bridge) emit(ev Event) {
	b.outMu.Lock()
	defer b.outMu.Unlock()
	_ = b.outEnc.Encode(ev)
}

func (b *Bridge) setWAState(state, label, phone, code string) {
	b.stateMu.Lock()
	b.waState = state
	if label != "" || state == "none" {
		b.waLabel = label
	}
	if phone != "" || state == "none" {
		b.waPhone = phone
	}
	b.waCode = code
	b.stateMu.Unlock()
	b.emitAccounts()
}

func (b *Bridge) emitAccounts() {
	b.stateMu.RLock()
	wa := AccountStatusDTO{
		State: b.waState,
		Label: b.waLabel,
		Phone: b.waPhone,
		Code:  b.waCode,
	}
	b.stateMu.RUnlock()
	tgSt := AccountStatusDTO{State: "none"}
	if b.tg != nil {
		tgSt = b.tg.statusDTO()
	}
	b.emit(Event{Type: "accounts", WA: &wa, TG: &tgSt})
}

func (b *Bridge) initDB() error {
	dbPath := filepath.Join(b.dataDir, "messages.db")
	db, err := sql.Open("sqlite3", dbPath+"?_journal_mode=WAL&_busy_timeout=5000")
	if err != nil {
		return err
	}
	b.db = db

	schema := `
	CREATE TABLE IF NOT EXISTS chats (
		jid TEXT PRIMARY KEY,
		platform TEXT NOT NULL DEFAULT 'whatsapp',
		name TEXT NOT NULL DEFAULT '',
		is_group INTEGER NOT NULL DEFAULT 0,
		is_pinned INTEGER NOT NULL DEFAULT 0,
		is_muted INTEGER NOT NULL DEFAULT 0,
		is_archived INTEGER NOT NULL DEFAULT 0,
		unread INTEGER NOT NULL DEFAULT 0,
		last_ts INTEGER NOT NULL DEFAULT 0,
		last_preview TEXT NOT NULL DEFAULT '',
		last_outgoing INTEGER NOT NULL DEFAULT 0,
		last_read INTEGER NOT NULL DEFAULT 0
	);
	CREATE TABLE IF NOT EXISTS tg_peers (
		jid TEXT PRIMARY KEY,
		peer_type TEXT NOT NULL,
		peer_id INTEGER NOT NULL,
		access_hash INTEGER NOT NULL DEFAULT 0,
		is_channel INTEGER NOT NULL DEFAULT 0,
		is_megagroup INTEGER NOT NULL DEFAULT 0
	);
	CREATE TABLE IF NOT EXISTS messages (
		id TEXT NOT NULL,
		chat_jid TEXT NOT NULL,
		sender_jid TEXT NOT NULL DEFAULT '',
		sender_name TEXT NOT NULL DEFAULT '',
		text TEXT NOT NULL DEFAULT '',
		timestamp INTEGER NOT NULL DEFAULT 0,
		outgoing INTEGER NOT NULL DEFAULT 0,
		is_read INTEGER NOT NULL DEFAULT 0,
		is_delivered INTEGER NOT NULL DEFAULT 0,
		is_edited INTEGER NOT NULL DEFAULT 0,
		quoted_id TEXT NOT NULL DEFAULT '',
		quoted_sender TEXT NOT NULL DEFAULT '',
		quoted_text TEXT NOT NULL DEFAULT '',
		media_json TEXT NOT NULL DEFAULT '',
		media_path TEXT NOT NULL DEFAULT '',
		PRIMARY KEY (chat_jid, id)
	);
	CREATE INDEX IF NOT EXISTS idx_messages_chat_ts ON messages(chat_jid, timestamp DESC);
	CREATE TABLE IF NOT EXISTS reactions (
		chat_jid TEXT NOT NULL,
		msg_id TEXT NOT NULL,
		sender_jid TEXT NOT NULL,
		emoji TEXT NOT NULL,
		is_mine INTEGER NOT NULL DEFAULT 0,
		PRIMARY KEY (chat_jid, msg_id, sender_jid)
	);
	`
	_, err = b.db.Exec(schema)
	if err != nil {
		return err
	}
	// Migrate existing DBs smoothly
	_, _ = b.db.Exec(`ALTER TABLE chats ADD COLUMN is_archived INTEGER NOT NULL DEFAULT 0`)
	_, _ = b.db.Exec(`ALTER TABLE chats ADD COLUMN platform TEXT NOT NULL DEFAULT 'whatsapp'`)
	return nil
}

func normalizeChatJID(j types.JID) string {
	j = j.ToNonAD()
	return j.String()
}

func (b *Bridge) resolveChatJID(ctx context.Context, j types.JID) types.JID {
	j = j.ToNonAD()
	if j.Server == types.HiddenUserServer && b.client != nil && b.client.Store != nil && b.client.Store.LIDs != nil {
		if pn, err := b.client.Store.LIDs.GetPNForLID(ctx, j); err == nil && !pn.IsEmpty() {
			return pn.ToNonAD()
		}
	}
	return j
}

func (b *Bridge) resolveName(jidStr string, pushName string) string {
	if isTelegramJID(jidStr) {
		if b.tg != nil {
			if n := b.tg.resolveName(jidStr); n != "" {
				return n
			}
		}
		if pushName != "" {
			return pushName
		}
		return jidStr
	}

	b.stateMu.RLock()
	if g, ok := b.groups[jidStr]; ok && g != "" {
		b.stateMu.RUnlock()
		return g
	}
	if c, ok := b.contacts[jidStr]; ok && c != "" {
		b.stateMu.RUnlock()
		return c
	}
	b.stateMu.RUnlock()

	if b.client != nil && b.client.Store != nil {
		if j, err := types.ParseJID(jidStr); err == nil {
			if info, err := b.client.Store.Contacts.GetContact(context.Background(), j); err == nil && info.Found {
				name := firstNonEmpty(info.FullName, info.FirstName, info.BusinessName, info.PushName)
				if name != "" {
					b.stateMu.Lock()
					b.contacts[jidStr] = name
					b.stateMu.Unlock()
					return name
				}
			}
		}
	}

	if pushName != "" {
		return pushName
	}

	if at := strings.IndexByte(jidStr, '@'); at > 0 {
		user := jidStr[:at]
		if len(user) >= 8 && isAllDigits(user) {
			return "+" + user
		}
		return user
	}
	return jidStr
}

func firstNonEmpty(vals ...string) string {
	for _, v := range vals {
		if strings.TrimSpace(v) != "" {
			return strings.TrimSpace(v)
		}
	}
	return ""
}

func isAllDigits(s string) bool {
	for _, r := range s {
		if r < '0' || r > '9' {
			return false
		}
	}
	return len(s) > 0
}

func previewForMessage(text string, meta *MediaMeta) string {
	t := strings.TrimSpace(strings.ReplaceAll(text, "\n", " "))
	if meta != nil {
		prefix := ""
		switch meta.Kind {
		case "audio":
			prefix = "🎤 Nota de voz"
		case "image":
			prefix = "📷 Foto"
		case "sticker":
			prefix = "🏷 Sticker"
		case "video":
			prefix = "🎬 Video"
		case "ptv":
			prefix = "◎ Videonota"
		default:
			if meta.Filename != "" {
				prefix = "📄 " + meta.Filename
			} else {
				prefix = "📎 Archivo"
			}
		}
		if t != "" {
			return prefix + " · " + t
		}
		return prefix
	}
	return t
}

func extractMessageContent(m *waE2E.Message) (text string, meta *MediaMeta, quotedID string, quotedSender string, quotedText string, reaction *waE2E.ReactionMessage, editedID string, revokedID string) {
	if m == nil {
		return
	}

	// Unwrap wrappers
	if m.GetViewOnceMessage() != nil && m.GetViewOnceMessage().GetMessage() != nil {
		m = m.GetViewOnceMessage().GetMessage()
	}
	if m.GetViewOnceMessageV2() != nil && m.GetViewOnceMessageV2().GetMessage() != nil {
		m = m.GetViewOnceMessageV2().GetMessage()
	}
	if m.GetEphemeralMessage() != nil && m.GetEphemeralMessage().GetMessage() != nil {
		m = m.GetEphemeralMessage().GetMessage()
	}
	if m.GetDocumentWithCaptionMessage() != nil && m.GetDocumentWithCaptionMessage().GetMessage() != nil {
		m = m.GetDocumentWithCaptionMessage().GetMessage()
	}
	if m.GetEditedMessage() != nil && m.GetEditedMessage().GetMessage() != nil {
		inner := m.GetEditedMessage().GetMessage()
		if pm := inner.GetProtocolMessage(); pm != nil && pm.GetEditedMessage() != nil {
			if pm.GetKey() != nil {
				editedID = pm.GetKey().GetID()
			}
			m = pm.GetEditedMessage()
		}
	}

	if pm := m.GetProtocolMessage(); pm != nil {
		if pm.GetType() == waE2E.ProtocolMessage_REVOKE && pm.GetKey() != nil {
			revokedID = pm.GetKey().GetID()
			return
		}
		if pm.GetType() == waE2E.ProtocolMessage_MESSAGE_EDIT && pm.GetEditedMessage() != nil {
			if pm.GetKey() != nil {
				editedID = pm.GetKey().GetID()
			}
			m = pm.GetEditedMessage()
		}
	}

	if rm := m.GetReactionMessage(); rm != nil {
		reaction = rm
		return
	}

	var ctxInfo *waE2E.ContextInfo

	if conv := m.GetConversation(); conv != "" {
		text = conv
	} else if ext := m.GetExtendedTextMessage(); ext != nil {
		text = ext.GetText()
		ctxInfo = ext.GetContextInfo()
	} else if img := m.GetImageMessage(); img != nil {
		text = img.GetCaption()
		ctxInfo = img.GetContextInfo()
		meta = &MediaMeta{
			DirectPath:    img.GetDirectPath(),
			URL:           img.GetURL(),
			MediaKey:      base64.StdEncoding.EncodeToString(img.GetMediaKey()),
			FileEncSHA256: base64.StdEncoding.EncodeToString(img.GetFileEncSHA256()),
			FileSHA256:    base64.StdEncoding.EncodeToString(img.GetFileSHA256()),
			MediaType:     string(whatsmeow.MediaImage),
			Mime:          firstNonEmpty(img.GetMimetype(), "image/jpeg"),
			Kind:          "image",
			SizeBytes:     int64(img.GetFileLength()),
		}
	} else if stk := m.GetStickerMessage(); stk != nil {
		ctxInfo = stk.GetContextInfo()
		meta = &MediaMeta{
			DirectPath:    stk.GetDirectPath(),
			URL:           stk.GetURL(),
			MediaKey:      base64.StdEncoding.EncodeToString(stk.GetMediaKey()),
			FileEncSHA256: base64.StdEncoding.EncodeToString(stk.GetFileEncSHA256()),
			FileSHA256:    base64.StdEncoding.EncodeToString(stk.GetFileSHA256()),
			MediaType:     string(whatsmeow.MediaImage),
			Mime:          firstNonEmpty(stk.GetMimetype(), "image/webp"),
			Kind:          "sticker",
			SizeBytes:     int64(stk.GetFileLength()),
		}
	} else if aud := m.GetAudioMessage(); aud != nil {
		ctxInfo = aud.GetContextInfo()
		meta = &MediaMeta{
			DirectPath:    aud.GetDirectPath(),
			URL:           aud.GetURL(),
			MediaKey:      base64.StdEncoding.EncodeToString(aud.GetMediaKey()),
			FileEncSHA256: base64.StdEncoding.EncodeToString(aud.GetFileEncSHA256()),
			FileSHA256:    base64.StdEncoding.EncodeToString(aud.GetFileSHA256()),
			MediaType:     string(whatsmeow.MediaAudio),
			Mime:          firstNonEmpty(aud.GetMimetype(), "audio/ogg"),
			Kind:          "audio",
			DurationSec:   int(aud.GetSeconds()),
			Waveform:      compactWaveform(aud.GetWaveform(), 20),
			SizeBytes:     int64(aud.GetFileLength()),
		}
	} else if ptv := m.GetPtvMessage(); ptv != nil {
		text = ptv.GetCaption()
		ctxInfo = ptv.GetContextInfo()
		meta = &MediaMeta{
			DirectPath:    ptv.GetDirectPath(),
			URL:           ptv.GetURL(),
			MediaKey:      base64.StdEncoding.EncodeToString(ptv.GetMediaKey()),
			FileEncSHA256: base64.StdEncoding.EncodeToString(ptv.GetFileEncSHA256()),
			FileSHA256:    base64.StdEncoding.EncodeToString(ptv.GetFileSHA256()),
			MediaType:     string(whatsmeow.MediaVideo),
			Mime:          firstNonEmpty(ptv.GetMimetype(), "video/mp4"),
			Kind:          "ptv",
			DurationSec:   int(ptv.GetSeconds()),
			SizeBytes:     int64(ptv.GetFileLength()),
		}
	} else if vid := m.GetVideoMessage(); vid != nil {
		text = vid.GetCaption()
		ctxInfo = vid.GetContextInfo()
		meta = &MediaMeta{
			DirectPath:    vid.GetDirectPath(),
			URL:           vid.GetURL(),
			MediaKey:      base64.StdEncoding.EncodeToString(vid.GetMediaKey()),
			FileEncSHA256: base64.StdEncoding.EncodeToString(vid.GetFileEncSHA256()),
			FileSHA256:    base64.StdEncoding.EncodeToString(vid.GetFileSHA256()),
			MediaType:     string(whatsmeow.MediaVideo),
			Mime:          firstNonEmpty(vid.GetMimetype(), "video/mp4"),
			Kind:          "video",
			DurationSec:   int(vid.GetSeconds()),
			SizeBytes:     int64(vid.GetFileLength()),
		}
	} else if doc := m.GetDocumentMessage(); doc != nil {
		text = doc.GetCaption()
		ctxInfo = doc.GetContextInfo()
		meta = &MediaMeta{
			DirectPath:    doc.GetDirectPath(),
			URL:           doc.GetURL(),
			MediaKey:      base64.StdEncoding.EncodeToString(doc.GetMediaKey()),
			FileEncSHA256: base64.StdEncoding.EncodeToString(doc.GetFileEncSHA256()),
			FileSHA256:    base64.StdEncoding.EncodeToString(doc.GetFileSHA256()),
			MediaType:     string(whatsmeow.MediaDocument),
			Mime:          firstNonEmpty(doc.GetMimetype(), "application/octet-stream"),
			Filename:      doc.GetFileName(),
			Kind:          "document",
			SizeBytes:     int64(doc.GetFileLength()),
		}
	} else if loc := m.GetLocationMessage(); loc != nil {
		ctxInfo = loc.GetContextInfo()
		label := firstNonEmpty(loc.GetName(), loc.GetAddress(), "Ubicación compartida")
		text = fmt.Sprintf("📍 %s (%.5f, %.5f)", label, loc.GetDegreesLatitude(), loc.GetDegreesLongitude())
	} else if ct := m.GetContactMessage(); ct != nil {
		ctxInfo = ct.GetContextInfo()
		text = "👤 Contacto: " + ct.GetDisplayName()
	}

	if ctxInfo != nil && ctxInfo.GetStanzaID() != "" {
		quotedID = ctxInfo.GetStanzaID()
		quotedSender = ctxInfo.GetParticipant()
		if qm := ctxInfo.GetQuotedMessage(); qm != nil {
			qt, qmeta, _, _, _, _, _, _ := extractMessageContent(qm)
			quotedText = previewForMessage(qt, qmeta)
		}
	}
	return
}

func (b *Bridge) upsertMessage(msg MessageDTO, meta *MediaMeta, incrementUnread bool) {
	mediaJSON := ""
	mediaPath := ""
	if meta != nil {
		if raw, err := json.Marshal(meta); err == nil {
			mediaJSON = string(raw)
		}
	}
	if msg.Media != nil && msg.Media.Path != "" {
		mediaPath = msg.Media.Path
	}

	_, _ = b.db.Exec(`
		INSERT INTO messages (id, chat_jid, sender_jid, sender_name, text, timestamp, outgoing, is_read, is_delivered, is_edited, quoted_id, quoted_sender, quoted_text, media_json, media_path)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT(chat_jid, id) DO UPDATE SET
			text = CASE WHEN excluded.text != '' THEN excluded.text ELSE messages.text END,
			is_read = MAX(messages.is_read, excluded.is_read),
			is_delivered = MAX(messages.is_delivered, excluded.is_delivered),
			is_edited = MAX(messages.is_edited, excluded.is_edited),
			media_json = CASE WHEN excluded.media_json != '' THEN excluded.media_json ELSE messages.media_json END,
			media_path = CASE WHEN excluded.media_path != '' THEN excluded.media_path ELSE messages.media_path END
	`, msg.ID, msg.ChatJID, msg.SenderJID, msg.SenderName, msg.Text, msg.Timestamp,
		boolToInt(msg.Outgoing), boolToInt(msg.Read), boolToInt(msg.Delivered), boolToInt(msg.Edited),
		msg.QuotedID, msg.QuotedSender, msg.QuotedText, mediaJSON, mediaPath)

	platform := "whatsapp"
	isGroup := strings.HasSuffix(msg.ChatJID, "@g.us")
	if isTelegramJID(msg.ChatJID) {
		platform = "telegram"
		isGroup = strings.HasPrefix(msg.ChatJID, "tg:c:") || strings.HasPrefix(msg.ChatJID, "tg:ch:")
	}
	chatName := b.resolveName(msg.ChatJID, "")
	preview := previewForMessage(msg.Text, meta)

	unreadInc := 0
	if incrementUnread && !msg.Outgoing {
		unreadInc = 1
	}

	_, _ = b.db.Exec(`
		INSERT INTO chats (jid, platform, name, is_group, unread, last_ts, last_preview, last_outgoing, last_read)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT(jid) DO UPDATE SET
			platform = excluded.platform,
			name = CASE WHEN excluded.name != '' AND excluded.name != chats.jid THEN excluded.name ELSE chats.name END,
			unread = chats.unread + ?,
			last_ts = CASE WHEN excluded.last_ts >= chats.last_ts THEN excluded.last_ts ELSE chats.last_ts END,
			last_preview = CASE WHEN excluded.last_ts >= chats.last_ts THEN excluded.last_preview ELSE chats.last_preview END,
			last_outgoing = CASE WHEN excluded.last_ts >= chats.last_ts THEN excluded.last_outgoing ELSE chats.last_outgoing END,
			last_read = CASE WHEN excluded.last_ts >= chats.last_ts THEN excluded.last_read ELSE chats.last_read END
	`, msg.ChatJID, platform, chatName, boolToInt(isGroup), unreadInc, msg.Timestamp, preview, boolToInt(msg.Outgoing), boolToInt(msg.Read), unreadInc)
}

func (b *Bridge) emitChats() {
	rows, err := b.db.Query(`
		SELECT jid, platform, name, is_group, is_pinned, is_muted, is_archived, unread, last_ts, last_preview, last_outgoing, last_read
		FROM chats
		WHERE jid != 'status@broadcast' AND jid != ''
		ORDER BY is_pinned DESC, last_ts DESC
		LIMIT 350
	`)
	if err != nil {
		return
	}
	defer rows.Close()

	var chats []ChatDTO
	for rows.Next() {
		var c ChatDTO
		var isGroup, isPinned, isMuted, isArchived, lastOut, lastRead int
		if err := rows.Scan(&c.JID, &c.Platform, &c.Name, &isGroup, &isPinned, &isMuted, &isArchived, &c.Unread, &c.LastTS, &c.LastPreview, &lastOut, &lastRead); err != nil {
			continue
		}
		if c.Platform == "" {
			if isTelegramJID(c.JID) {
				c.Platform = "telegram"
			} else {
				c.Platform = "whatsapp"
			}
		}
		c.IsGroup = isGroup != 0
		c.IsPinned = isPinned != 0
		c.IsMuted = isMuted != 0
		c.IsArchived = isArchived != 0
		c.LastOutgoing = lastOut != 0
		c.LastRead = lastRead != 0
		if resolved := b.resolveName(c.JID, ""); resolved != "" {
			c.Name = resolved
		}
		b.stateMu.RLock()
		if p, ok := b.presences[c.JID]; ok {
			c.Online = p.Online
			c.LastSeen = p.LastSeen
		}
		c.Typing = b.typing[c.JID]
		b.stateMu.RUnlock()
		chats = append(chats, c)
	}
	b.emit(Event{Type: "chats", Chats: chats})
}

func (b *Bridge) loadReactions(chatJID, msgID string) []ReactionDTO {
	rows, err := b.db.Query(`SELECT emoji, is_mine FROM reactions WHERE chat_jid = ? AND msg_id = ?`, chatJID, msgID)
	if err != nil {
		return nil
	}
	defer rows.Close()
	counts := map[string]int{}
	mine := map[string]bool{}
	for rows.Next() {
		var emoji string
		var isMine int
		if rows.Scan(&emoji, &isMine) == nil && emoji != "" {
			counts[emoji]++
			if isMine != 0 {
				mine[emoji] = true
			}
		}
	}
	if len(counts) == 0 {
		return nil
	}
	out := make([]ReactionDTO, 0, len(counts))
	for e, cnt := range counts {
		out = append(out, ReactionDTO{Emoji: e, Count: cnt, Mine: mine[e]})
	}
	sort.Slice(out, func(i, j int) bool {
		if out[i].Count != out[j].Count {
			return out[i].Count > out[j].Count
		}
		return out[i].Emoji < out[j].Emoji
	})
	return out
}

func (b *Bridge) emitMessages(chatJID string, limit int) {
	if limit <= 0 {
		limit = 80
	}
	rows, err := b.db.Query(`
		SELECT id, chat_jid, sender_jid, sender_name, text, timestamp, outgoing, is_read, is_delivered, is_edited,
		       quoted_id, quoted_sender, quoted_text, media_json, media_path
		FROM messages
		WHERE chat_jid = ?
		ORDER BY timestamp DESC
		LIMIT ?
	`, chatJID, limit)
	if err != nil {
		return
	}
	defer rows.Close()

	var msgs []MessageDTO
	var autoDownload []string
	for rows.Next() {
		var m MessageDTO
		var outgoing, isRead, isDeliv, isEdited int
		var mediaJSON, mediaPath string
		if err := rows.Scan(&m.ID, &m.ChatJID, &m.SenderJID, &m.SenderName, &m.Text, &m.Timestamp,
			&outgoing, &isRead, &isDeliv, &isEdited,
			&m.QuotedID, &m.QuotedSender, &m.QuotedText, &mediaJSON, &mediaPath); err != nil {
			continue
		}
		m.Outgoing = outgoing != 0
		m.Read = isRead != 0
		m.Delivered = isDeliv != 0
		m.Edited = isEdited != 0
		if m.SenderJID != "" {
			m.SenderName = b.resolveName(m.SenderJID, m.SenderName)
		}
		if m.QuotedSender != "" {
			m.QuotedSender = b.resolveName(m.QuotedSender, m.QuotedSender)
		}
		m.Reactions = b.loadReactions(chatJID, m.ID)

		if mediaJSON != "" {
			var meta MediaMeta
			if json.Unmarshal([]byte(mediaJSON), &meta) == nil {
				downloaded := false
				if mediaPath != "" {
					if _, statErr := os.Stat(mediaPath); statErr == nil {
						downloaded = true
					} else {
						mediaPath = ""
					}
				}
				b.stateMu.RLock()
				dl := b.downloading[chatJID+":"+m.ID]
				b.stateMu.RUnlock()
				m.Media = &MediaDTO{
					Kind:        meta.Kind,
					Mime:        meta.Mime,
					Filename:    meta.Filename,
					DurationSec: meta.DurationSec,
					Waveform:    meta.Waveform,
					Path:        mediaPath,
					Downloaded:  downloaded,
					Downloading: dl,
					SizeBytes:   meta.SizeBytes,
				}
				// Auto-download recent stickers, photos, voice notes, ptv (<= 6 MB) for instant inline display
				if !downloaded && !dl && len(autoDownload) < 12 &&
					(meta.Kind == "sticker" || meta.Kind == "image" || meta.Kind == "audio" || meta.Kind == "ptv") &&
					(meta.SizeBytes == 0 || meta.SizeBytes <= 6*1024*1024) {
					autoDownload = append(autoDownload, m.ID)
				}
			}
		}
		msgs = append(msgs, m)
	}

	// Reverse so oldest -> newest
	for i, j := 0, len(msgs)-1; i < j; i, j = i+1, j-1 {
		msgs[i], msgs[j] = msgs[j], msgs[i]
	}

	b.emit(Event{Type: "messages", ChatJID: chatJID, Messages: msgs})

	// Subscribe to presence for WhatsApp DM chats
	if !isTelegramJID(chatJID) && !strings.HasSuffix(chatJID, "@g.us") && b.client != nil && b.client.IsConnected() {
		b.stateMu.Lock()
		already := b.subscribed[chatJID]
		if !already {
			b.subscribed[chatJID] = true
		}
		b.stateMu.Unlock()
		if !already {
			if jid, err := types.ParseJID(chatJID); err == nil {
				go func() {
					_ = b.client.SubscribePresence(context.Background(), jid)
				}()
			}
		}
	}

	// Background auto-download for recent media in this chat
	for _, mid := range autoDownload {
		if isTelegramJID(chatJID) {
			if b.tg != nil {
				go b.tg.downloadMedia(chatJID, mid)
			}
		} else {
			go b.downloadMedia(chatJID, mid)
		}
	}
}

func extForMedia(meta MediaMeta) string {
	if meta.Filename != "" {
		if ext := filepath.Ext(meta.Filename); ext != "" {
			return ext
		}
	}
	switch meta.Kind {
	case "audio":
		return ".ogg"
	case "sticker":
		return ".webp"
	case "image":
		if strings.Contains(meta.Mime, "png") {
			return ".png"
		}
		if strings.Contains(meta.Mime, "gif") {
			return ".gif"
		}
		return ".jpg"
	case "video", "ptv":
		return ".mp4"
	}
	if exts, err := mime.ExtensionsByType(meta.Mime); err == nil && len(exts) > 0 {
		return exts[0]
	}
	return ".bin"
}

func (b *Bridge) downloadMedia(chatJID, msgID string) {
	if b.client == nil || !b.client.IsConnected() {
		return
	}
	key := chatJID + ":" + msgID
	b.stateMu.Lock()
	if b.downloading[key] {
		b.stateMu.Unlock()
		return
	}
	b.downloading[key] = true
	b.stateMu.Unlock()

	defer func() {
		b.stateMu.Lock()
		delete(b.downloading, key)
		b.stateMu.Unlock()
	}()

	var mediaJSON, existingPath string
	err := b.db.QueryRow(`SELECT media_json, media_path FROM messages WHERE chat_jid = ? AND id = ?`, chatJID, msgID).Scan(&mediaJSON, &existingPath)
	if err != nil || mediaJSON == "" {
		return
	}
	if existingPath != "" {
		if _, stErr := os.Stat(existingPath); stErr == nil {
			b.emit(Event{Type: "media_ready", ChatJID: chatJID, MsgID: msgID, Path: existingPath})
			return
		}
	}

	var meta MediaMeta
	if json.Unmarshal([]byte(mediaJSON), &meta) != nil {
		return
	}
	mediaKey, _ := base64.StdEncoding.DecodeString(meta.MediaKey)
	encHash, _ := base64.StdEncoding.DecodeString(meta.FileEncSHA256)
	fileHash, _ := base64.StdEncoding.DecodeString(meta.FileSHA256)
	mt := whatsmeow.MediaType(meta.MediaType)

	ctx, cancel := context.WithTimeout(context.Background(), 45*time.Second)
	defer cancel()

	var data []byte
	mmsType := mmsTypeFor(mt)
	if meta.DirectPath != "" {
		data, err = b.client.DownloadMediaWithPath(ctx, meta.DirectPath, encHash, fileHash, mediaKey, mt, mmsType, false)
	}
	if (err != nil || len(data) == 0) && meta.URL != "" {
		if idx := strings.Index(meta.URL, "/v/"); idx >= 0 {
			data, err = b.client.DownloadMediaWithPath(ctx, meta.URL[idx:], encHash, fileHash, mediaKey, mt, mmsType, true)
		}
	}
	if err != nil || len(data) == 0 {
		return
	}

	safeID := strings.Map(func(r rune) rune {
		if (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9') || r == '-' || r == '_' {
			return r
		}
		return '_'
	}, msgID)
	outPath := filepath.Join(b.mediaDir, safeID+extForMedia(meta))
	if err := os.WriteFile(outPath, data, 0o600); err != nil {
		return
	}

	if (meta.Kind == "audio" || meta.Kind == "ptv" || meta.Kind == "video") && meta.DurationSec == 0 {
		if d := probeDurationSec(outPath); d > 0 {
			meta.DurationSec = d
			if updated, mErr := json.Marshal(meta); mErr == nil {
				_, _ = b.db.Exec(`UPDATE messages SET media_json = ? WHERE chat_jid = ? AND id = ?`, string(updated), chatJID, msgID)
			}
		}
	}

	_, _ = b.db.Exec(`UPDATE messages SET media_path = ? WHERE chat_jid = ? AND id = ?`, outPath, chatJID, msgID)
	b.emit(Event{Type: "media_ready", ChatJID: chatJID, MsgID: msgID, Path: outPath, DurationSec: meta.DurationSec})
}

func mmsTypeFor(mt whatsmeow.MediaType) string {
	switch mt {
	case whatsmeow.MediaImage:
		return "image"
	case whatsmeow.MediaVideo:
		return "video"
	case whatsmeow.MediaAudio:
		return "audio"
	case whatsmeow.MediaDocument:
		return "document"
	default:
		return "document"
	}
}

func compactWaveform(raw []byte, bars int) []int {
	if len(raw) == 0 || bars <= 0 {
		return nil
	}
	out := make([]int, bars)
	for i := 0; i < bars; i++ {
		start := (i * len(raw)) / bars
		end := ((i + 1) * len(raw)) / bars
		if end <= start {
			end = start + 1
		}
		if end > len(raw) {
			end = len(raw)
		}
		sum := 0
		for j := start; j < end; j++ {
			sum += int(raw[j])
		}
		avg := sum / (end - start)
		level := (avg * 7) / 100
		if level < 0 {
			level = 0
		}
		if level > 7 {
			level = 7
		}
		out[i] = level
	}
	return out
}

func probeDurationSec(path string) int {
	out, err := exec.Command("ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "default=noprint_wrappers=1:nokey=1", path).Output()
	if err != nil {
		return 0
	}
	s := strings.TrimSpace(string(out))
	if f, err := strconv.ParseFloat(s, 64); err == nil && f > 0 {
		d := int(f + 0.5)
		if d < 1 {
			d = 1
		}
		return d
	}
	return 0
}

func (b *Bridge) handleEvent(rawEvt interface{}) {
	ctx := context.Background()
	switch evt := rawEvt.(type) {
	case *events.Connected:
		phone := ""
		name := ""
		if b.client.Store != nil && b.client.Store.ID != nil {
			phone = "+" + b.client.Store.ID.User
			name = b.client.Store.PushName
		}
		b.setWAState("online", firstNonEmpty(name, phone), phone, "")
		b.emit(Event{Type: "status", State: "online", Phone: phone, Name: name})
		go b.syncContactsAndGroups()
		b.emitChats()

	case *events.Disconnected:
		b.setWAState("offline", "", "", "")
		b.emit(Event{Type: "status", State: "offline"})

	case *events.LoggedOut:
		b.setWAState("none", "", "", "")
		b.emit(Event{Type: "status", State: "offline", Message: "Sesión de WhatsApp cerrada desde el teléfono"})

	case *events.HistorySync:
		if evt.Data == nil {
			return
		}
		for _, conv := range evt.Data.GetConversations() {
			rawJID := conv.GetID()
			if rawJID == "" || rawJID == "status@broadcast" {
				continue
			}
			parsed, err := types.ParseJID(rawJID)
			if err != nil {
				continue
			}
			chatJID := normalizeChatJID(b.resolveChatJID(ctx, parsed))
			if conv.GetName() != "" {
				b.stateMu.Lock()
				if strings.HasSuffix(chatJID, "@g.us") {
					b.groups[chatJID] = conv.GetName()
				} else if b.contacts[chatJID] == "" {
					b.contacts[chatJID] = conv.GetName()
				}
				b.stateMu.Unlock()
			}
			isGroup := strings.HasSuffix(chatJID, "@g.us")
			pinned := conv.GetPinned() > 0
			muted := conv.GetMuteEndTime() > uint64(time.Now().Unix())
			archived := conv.GetArchived()
			unread := int(conv.GetUnreadCount())
			lastTS := int64(conv.GetConversationTimestamp())
			chatName := firstNonEmpty(conv.GetName(), b.resolveName(chatJID, ""))

			_, _ = b.db.Exec(`
				INSERT INTO chats (jid, name, is_group, is_pinned, is_muted, is_archived, unread, last_ts)
				VALUES (?, ?, ?, ?, ?, ?, ?, ?)
				ON CONFLICT(jid) DO UPDATE SET
					name = CASE WHEN excluded.name != '' AND excluded.name != chats.jid THEN excluded.name ELSE chats.name END,
					is_pinned = excluded.is_pinned,
					is_muted = excluded.is_muted,
					is_archived = excluded.is_archived,
					unread = CASE WHEN excluded.unread > 0 THEN excluded.unread ELSE chats.unread END,
					last_ts = MAX(chats.last_ts, excluded.last_ts)
			`, chatJID, chatName, boolToInt(isGroup), boolToInt(pinned), boolToInt(muted), boolToInt(archived), unread, lastTS)

			for _, hm := range conv.GetMessages() {
				wm := hm.GetMessage()
				if wm == nil || wm.GetKey() == nil || wm.GetMessage() == nil {
					continue
				}
				msgID := wm.GetKey().GetID()
				if msgID == "" {
					continue
				}
				text, meta, qid, qsender, qtext, react, editedID, revokedID := extractMessageContent(wm.GetMessage())
				if revokedID != "" {
					_, _ = b.db.Exec(`DELETE FROM messages WHERE chat_jid = ? AND id = ?`, chatJID, revokedID)
					continue
				}
				if react != nil && react.GetKey() != nil {
					targetID := react.GetKey().GetID()
					rSender := wm.GetKey().GetParticipant()
					if wm.GetKey().GetFromMe() {
						rSender = "me"
					}
					if react.GetText() == "" {
						_, _ = b.db.Exec(`DELETE FROM reactions WHERE chat_jid = ? AND msg_id = ? AND sender_jid = ?`, chatJID, targetID, rSender)
					} else {
						_, _ = b.db.Exec(`INSERT OR REPLACE INTO reactions (chat_jid, msg_id, sender_jid, emoji, is_mine) VALUES (?, ?, ?, ?, ?)`,
							chatJID, targetID, rSender, react.GetText(), boolToInt(wm.GetKey().GetFromMe()))
					}
					continue
				}
				if text == "" && meta == nil {
					continue
				}
				if editedID != "" {
					msgID = editedID
				}
				senderJID := chatJID
				if wm.GetKey().GetParticipant() != "" {
					if pj, pErr := types.ParseJID(wm.GetKey().GetParticipant()); pErr == nil {
						senderJID = normalizeChatJID(b.resolveChatJID(ctx, pj))
					}
				}
				ts := int64(wm.GetMessageTimestamp())
				dto := MessageDTO{
					ID:           msgID,
					ChatJID:      chatJID,
					SenderJID:    senderJID,
					SenderName:   b.resolveName(senderJID, wm.GetPushName()),
					Text:         text,
					Timestamp:    ts,
					Outgoing:     wm.GetKey().GetFromMe(),
					Read:         wm.GetStatus() >= 4,
					Delivered:    wm.GetStatus() >= 3,
					Edited:       editedID != "",
					QuotedID:     qid,
					QuotedSender: qsender,
					QuotedText:   qtext,
				}
				b.upsertMessage(dto, meta, false)
			}
		}
		b.emitChats()
		b.stateMu.RLock()
		active := b.activeChat
		b.stateMu.RUnlock()
		if active != "" {
			b.emitMessages(active, 80)
		}

	case *events.Message:
		chatJIDRaw := b.resolveChatJID(ctx, evt.Info.Chat)
		chatJID := normalizeChatJID(chatJIDRaw)
		if chatJID == "status@broadcast" || chatJID == "" {
			return
		}
		senderJIDRaw := b.resolveChatJID(ctx, evt.Info.Sender)
		senderJID := normalizeChatJID(senderJIDRaw)
		if evt.Info.PushName != "" && !evt.Info.IsFromMe {
			b.stateMu.Lock()
			if b.contacts[senderJID] == "" {
				b.contacts[senderJID] = evt.Info.PushName
			}
			b.stateMu.Unlock()
		}

		text, meta, qid, qsender, qtext, react, editedID, revokedID := extractMessageContent(evt.Message)
		if revokedID != "" {
			_, _ = b.db.Exec(`DELETE FROM messages WHERE chat_jid = ? AND id = ?`, chatJID, revokedID)
			b.stateMu.RLock()
			active := b.activeChat
			b.stateMu.RUnlock()
			if active == chatJID {
				b.emitMessages(chatJID, 80)
			}
			b.emitChats()
			return
		}
		if react != nil && react.GetKey() != nil {
			targetID := react.GetKey().GetID()
			rSender := senderJID
			if evt.Info.IsFromMe {
				rSender = "me"
			}
			if react.GetText() == "" {
				_, _ = b.db.Exec(`DELETE FROM reactions WHERE chat_jid = ? AND msg_id = ? AND sender_jid = ?`, chatJID, targetID, rSender)
			} else {
				_, _ = b.db.Exec(`INSERT OR REPLACE INTO reactions (chat_jid, msg_id, sender_jid, emoji, is_mine) VALUES (?, ?, ?, ?, ?)`,
					chatJID, targetID, rSender, react.GetText(), boolToInt(evt.Info.IsFromMe))
			}
			b.stateMu.RLock()
			active := b.activeChat
			b.stateMu.RUnlock()
			if active == chatJID {
				b.emitMessages(chatJID, 80)
			}
			return
		}
		if text == "" && meta == nil {
			return
		}

		msgID := evt.Info.ID
		if editedID != "" {
			msgID = editedID
		}
		if qsender != "" {
			if qj, qErr := types.ParseJID(qsender); qErr == nil {
				qsender = b.resolveName(normalizeChatJID(b.resolveChatJID(ctx, qj)), "")
			}
		}

		dto := MessageDTO{
			ID:           msgID,
			ChatJID:      chatJID,
			SenderJID:    senderJID,
			SenderName:   b.resolveName(senderJID, evt.Info.PushName),
			Text:         text,
			Timestamp:    evt.Info.Timestamp.Unix(),
			Outgoing:     evt.Info.IsFromMe,
			Delivered:    evt.Info.IsFromMe,
			Edited:       editedID != "",
			QuotedID:     qid,
			QuotedSender: qsender,
			QuotedText:   qtext,
		}
		if meta != nil {
			dto.Media = &MediaDTO{
				Kind:        meta.Kind,
				Mime:        meta.Mime,
				Filename:    meta.Filename,
				DurationSec: meta.DurationSec,
				Waveform:    meta.Waveform,
				SizeBytes:   meta.SizeBytes,
			}
		}

		b.upsertMessage(dto, meta, true)
		b.emit(Event{Type: "message", ChatJID: chatJID, Msg: &dto})
		b.emitChats()

		// Auto-download incoming stickers/photos/voice notes/ptv for immediate display
		if meta != nil && (meta.Kind == "sticker" || meta.Kind == "image" || meta.Kind == "audio" || meta.Kind == "ptv") &&
			(meta.SizeBytes == 0 || meta.SizeBytes <= 6*1024*1024) {
			go b.downloadMedia(chatJID, msgID)
		}

	case *events.Receipt:
		chatJID := normalizeChatJID(b.resolveChatJID(ctx, evt.Chat))
		isRead := evt.Type == types.ReceiptTypeRead || evt.Type == types.ReceiptTypeReadSelf || evt.Type == types.ReceiptTypePlayed
		ids := make([]string, 0, len(evt.MessageIDs))
		for _, id := range evt.MessageIDs {
			s := string(id)
			ids = append(ids, s)
			if isRead {
				_, _ = b.db.Exec(`UPDATE messages SET is_read = 1, is_delivered = 1 WHERE chat_jid = ? AND id = ?`, chatJID, s)
			} else {
				_, _ = b.db.Exec(`UPDATE messages SET is_delivered = 1 WHERE chat_jid = ? AND id = ?`, chatJID, s)
			}
		}
		if isRead {
			_, _ = b.db.Exec(`UPDATE chats SET last_read = 1 WHERE jid = ? AND last_outgoing = 1`, chatJID)
		}
		b.emit(Event{Type: "receipt", ChatJID: chatJID, MsgIDs: ids, Read: isRead})

	case *events.Presence:
		jid := normalizeChatJID(b.resolveChatJID(ctx, evt.From))
		online := !evt.Unavailable
		lastSeen := int64(0)
		if !evt.LastSeen.IsZero() {
			lastSeen = evt.LastSeen.Unix()
		}
		b.stateMu.Lock()
		b.presences[jid] = presenceInfo{Online: online, LastSeen: lastSeen}
		b.stateMu.Unlock()
		b.emit(Event{Type: "presence", ChatJID: jid, Online: online, LastSeen: lastSeen})

	case *events.Archive:
		chatJID := normalizeChatJID(b.resolveChatJID(ctx, evt.JID))
		archived := evt.Action != nil && evt.Action.GetArchived()
		_, _ = b.db.Exec(`UPDATE chats SET is_archived = ? WHERE jid = ?`, boolToInt(archived), chatJID)
		b.emitChats()

	case *events.ChatPresence:
		chatJID := normalizeChatJID(b.resolveChatJID(ctx, evt.Chat))
		senderJID := normalizeChatJID(b.resolveChatJID(ctx, evt.Sender))
		senderName := b.resolveName(senderJID, "")
		state := "paused"
		if evt.State == types.ChatPresenceComposing {
			if evt.Media == types.ChatPresenceMediaAudio {
				state = "recording"
			} else {
				state = "composing"
			}
		}
		b.stateMu.Lock()
		if state == "paused" {
			delete(b.typing, chatJID)
		} else {
			b.typing[chatJID] = state
		}
		b.stateMu.Unlock()
		b.emit(Event{Type: "typing", ChatJID: chatJID, SenderName: senderName, TypingState: state})
	}
}

func (b *Bridge) syncContactsAndGroups() {
	ctx := context.Background()
	if contacts, err := b.client.Store.Contacts.GetAllContacts(ctx); err == nil {
		b.stateMu.Lock()
		for jid, info := range contacts {
			name := firstNonEmpty(info.FullName, info.FirstName, info.BusinessName, info.PushName)
			if name != "" {
				b.contacts[normalizeChatJID(jid)] = name
			}
		}
		b.stateMu.Unlock()
	}
	if groups, err := b.client.GetJoinedGroups(ctx); err == nil {
		b.stateMu.Lock()
		for _, g := range groups {
			if g.Name != "" {
				b.groups[normalizeChatJID(g.JID)] = g.Name
			}
		}
		b.stateMu.Unlock()
	}
	b.emitChats()
}

func (b *Bridge) startWhatsApp(forcePair bool) {
	ctx := context.Background()
	if b.client == nil {
		if b.waContainer == nil {
			return
		}
		deviceStore, err := b.waContainer.GetFirstDevice(ctx)
		if err != nil {
			b.emit(Event{Type: "error", Message: "Error obteniendo dispositivo WA: " + err.Error()})
			return
		}
		b.client = whatsmeow.NewClient(deviceStore, waLog.Noop)
		b.client.AddEventHandler(b.handleEvent)
	}

	if b.client.Store.ID == nil {
		if !forcePair {
			b.setWAState("none", "", "", "")
			return
		}
		b.stateMu.Lock()
		if b.waQRRunning {
			b.stateMu.Unlock()
			return
		}
		b.waQRRunning = true
		b.stateMu.Unlock()

		b.setWAState("connecting", "", "", "")
		qrChan, err := b.client.GetQRChannel(ctx)
		if err != nil {
			b.stateMu.Lock()
			b.waQRRunning = false
			b.stateMu.Unlock()
			b.emit(Event{Type: "error", Message: "Error iniciando QR WhatsApp: " + err.Error()})
			b.setWAState("none", "", "", "")
			return
		}
		if err := b.client.Connect(); err != nil {
			b.stateMu.Lock()
			b.waQRRunning = false
			b.stateMu.Unlock()
			b.emit(Event{Type: "error", Message: "Error conectando WhatsApp: " + err.Error()})
			b.setWAState("none", "", "", "")
			return
		}
		go func() {
			defer func() {
				b.stateMu.Lock()
				b.waQRRunning = false
				b.stateMu.Unlock()
			}()
			for evt := range qrChan {
				switch evt.Event {
				case "code":
					b.setWAState("qr", "", "", "")
					b.emit(Event{Type: "status", State: "qr"})
					b.emit(Event{Type: "qr", Code: evt.Code, Rows: renderQRHalfBlocks(evt.Code)})
				case "success":
					b.setWAState("connecting", "", "", "")
					b.emit(Event{Type: "status", State: "connecting"})
				case "timeout":
					b.emit(Event{Type: "error", Message: "El código QR expiró. Abre F3 → WhatsApp para generar otro."})
					b.setWAState("none", "", "", "")
				}
			}
		}()
	} else {
		b.setWAState("connecting", "", "", "")
		if err := b.client.Connect(); err != nil {
			b.emit(Event{Type: "error", Message: "Error reconectando WhatsApp: " + err.Error()})
			b.setWAState("offline", "", "", "")
		}
	}
}

func (b *Bridge) logoutWhatsApp() {
	ctx := context.Background()
	if b.client != nil {
		if b.client.IsLoggedIn() {
			_ = b.client.Logout(ctx)
		}
		b.client.Disconnect()
		b.client = nil
	}
	if b.waContainer != nil {
		if dev, err := b.waContainer.GetFirstDevice(ctx); err == nil && dev.ID != nil {
			_ = dev.Delete(ctx)
		}
	}
	_, _ = b.db.Exec(`DELETE FROM chats WHERE platform = 'whatsapp' OR jid NOT LIKE 'tg:%'`)
	_, _ = b.db.Exec(`DELETE FROM messages WHERE chat_jid NOT LIKE 'tg:%'`)
	_, _ = b.db.Exec(`DELETE FROM reactions WHERE chat_jid NOT LIKE 'tg:%'`)
	b.setWAState("none", "", "", "")
	b.emitChats()
}

func (b *Bridge) handleCommand(c Command) {
	ctx := context.Background()
	switch c.Cmd {
	case "wa_connect":
		go b.startWhatsApp(true)
		return

	case "wa_logout":
		go b.logoutWhatsApp()
		return

	case "tg_connect":
		if b.tg != nil {
			go b.tg.startWithConfig(c.APIID, c.APIHash, c.Phone)
		}
		return

	case "tg_code":
		if b.tg != nil {
			b.tg.submitCode(c.Code)
		}
		return

	case "tg_password":
		if b.tg != nil {
			b.tg.submitPassword(c.Password)
		}
		return

	case "tg_logout":
		if b.tg != nil {
			go b.tg.logout()
		}
		return

	case "load_messages":
		b.stateMu.Lock()
		b.activeChat = c.ChatJID
		b.stateMu.Unlock()
		b.emitMessages(c.ChatJID, c.Limit)
		if isTelegramJID(c.ChatJID) && b.tg != nil {
			go b.tg.loadHistory(c.ChatJID, c.Limit)
		}

	case "mark_read":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.markRead(c)
			}
			return
		}
		_, _ = b.db.Exec(`UPDATE chats SET unread = 0 WHERE jid = ?`, c.ChatJID)
		_, _ = b.db.Exec(`UPDATE messages SET is_read = 1 WHERE chat_jid = ? AND outgoing = 0`, c.ChatJID)
		if b.client != nil && b.client.IsConnected() {
			if chatJID, err := types.ParseJID(c.ChatJID); err == nil {
				msgIDs := c.MsgIDs
				if len(msgIDs) == 0 {
					rows, qErr := b.db.Query(`SELECT id FROM messages WHERE chat_jid = ? AND outgoing = 0 ORDER BY timestamp DESC LIMIT 15`, c.ChatJID)
					if qErr == nil {
						for rows.Next() {
							var id string
							if rows.Scan(&id) == nil && id != "" {
								msgIDs = append(msgIDs, id)
							}
						}
						rows.Close()
					}
				}
				if len(msgIDs) > 0 {
					ids := make([]types.MessageID, 0, len(msgIDs))
					for _, id := range msgIDs {
						ids = append(ids, types.MessageID(id))
					}
					_ = b.client.MarkRead(ctx, ids, time.Now(), chatJID, types.EmptyJID)
				}
			}
		}
		b.emitChats()

	case "send_text":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.sendText(c)
			}
			return
		}
		if b.client == nil || !b.client.IsConnected() || strings.TrimSpace(c.Text) == "" {
			return
		}
		chatJID, err := types.ParseJID(c.ChatJID)
		if err != nil {
			b.emit(Event{Type: "error", Message: "JID inválido: " + err.Error()})
			return
		}
		var waMsg waE2E.Message
		var qSender, qText string
		if c.QuotedID != "" {
			var qSenderJID string
			_ = b.db.QueryRow(`SELECT sender_jid, text FROM messages WHERE chat_jid = ? AND id = ?`, c.ChatJID, c.QuotedID).Scan(&qSenderJID, &qText)
			qSender = b.resolveName(qSenderJID, "")
			waMsg.ExtendedTextMessage = &waE2E.ExtendedTextMessage{
				Text: proto.String(c.Text),
				ContextInfo: &waE2E.ContextInfo{
					StanzaID:      proto.String(c.QuotedID),
					Participant:   proto.String(qSenderJID),
					QuotedMessage: &waE2E.Message{Conversation: proto.String(qText)},
				},
			}
		} else {
			waMsg.Conversation = proto.String(c.Text)
		}
		resp, err := b.client.SendMessage(ctx, chatJID, &waMsg)
		if err != nil {
			b.emit(Event{Type: "error", Message: "No se pudo enviar: " + err.Error()})
			return
		}
		selfJID := ""
		if b.client.Store.ID != nil {
			selfJID = normalizeChatJID(*b.client.Store.ID)
		}
		dto := MessageDTO{
			ID:           resp.ID,
			ChatJID:      c.ChatJID,
			SenderJID:    selfJID,
			SenderName:   "Tú",
			Text:         c.Text,
			Timestamp:    resp.Timestamp.Unix(),
			Outgoing:     true,
			Delivered:    true,
			QuotedID:     c.QuotedID,
			QuotedSender: qSender,
			QuotedText:   qText,
		}
		b.upsertMessage(dto, nil, false)
		b.emit(Event{Type: "message", ChatJID: c.ChatJID, Msg: &dto})
		b.emitChats()

	case "send_media":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.sendMedia(c)
			}
			return
		}
		go b.handleSendMedia(c)

	case "download_media":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.downloadMedia(c.ChatJID, c.MsgID)
			}
			return
		}
		go b.downloadMedia(c.ChatJID, c.MsgID)

	case "react":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.react(c)
			}
			return
		}
		if b.client == nil || !b.client.IsConnected() {
			return
		}
		if chatJID, err := types.ParseJID(c.ChatJID); err == nil {
			var senderJIDStr string
			_ = b.db.QueryRow(`SELECT sender_jid FROM messages WHERE chat_jid = ? AND id = ?`, c.ChatJID, c.MsgID).Scan(&senderJIDStr)
			senderJID, _ := types.ParseJID(senderJIDStr)
			_, err = b.client.SendMessage(ctx, chatJID, b.client.BuildReaction(chatJID, senderJID, c.MsgID, c.Emoji))
			if err == nil {
				if c.Emoji == "" {
					_, _ = b.db.Exec(`DELETE FROM reactions WHERE chat_jid = ? AND msg_id = ? AND sender_jid = 'me'`, c.ChatJID, c.MsgID)
				} else {
					_, _ = b.db.Exec(`INSERT OR REPLACE INTO reactions (chat_jid, msg_id, sender_jid, emoji, is_mine) VALUES (?, ?, 'me', ?, 1)`, c.ChatJID, c.MsgID, c.Emoji)
				}
				b.emitMessages(c.ChatJID, 80)
			}
		}

	case "delete":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.deleteMessage(c)
			}
			return
		}
		if b.client == nil || !b.client.IsConnected() {
			return
		}
		if chatJID, err := types.ParseJID(c.ChatJID); err == nil {
			_, err = b.client.SendMessage(ctx, chatJID, b.client.BuildRevoke(chatJID, types.EmptyJID, c.MsgID))
			if err == nil {
				_, _ = b.db.Exec(`DELETE FROM messages WHERE chat_jid = ? AND id = ?`, c.ChatJID, c.MsgID)
				b.emitMessages(c.ChatJID, 80)
				b.emitChats()
			}
		}

	case "typing":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.setTyping(c)
			}
			return
		}
		if b.client == nil || !b.client.IsConnected() {
			return
		}
		if chatJID, err := types.ParseJID(c.ChatJID); err == nil {
			state := types.ChatPresencePaused
			if c.State == "composing" {
				state = types.ChatPresenceComposing
			}
			_ = b.client.SendChatPresence(ctx, chatJID, state, types.ChatPresenceMediaText)
		}

	case "pair_phone":
		if b.client != nil && !b.client.IsLoggedIn() && c.Phone != "" {
			go func() {
				phone := strings.TrimPrefix(strings.TrimSpace(c.Phone), "+")
				code, err := b.client.PairPhone(context.Background(), phone, true, whatsmeow.PairClientFirefox, "termi-chat")
				if err != nil {
					b.emit(Event{Type: "error", Message: "Error vinculando número: " + err.Error()})
					return
				}
				b.setWAState("pair_code", "", phone, code)
				b.emit(Event{Type: "status", State: "pair_code", Code: code})
			}()
		}

	case "archive":
		if isTelegramJID(c.ChatJID) {
			if b.tg != nil {
				go b.tg.archive(c)
			}
			return
		}
		_, _ = b.db.Exec(`UPDATE chats SET is_archived = ? WHERE jid = ?`, boolToInt(c.Archived), c.ChatJID)
		if b.client != nil && b.client.IsConnected() {
			if chatJID, err := types.ParseJID(c.ChatJID); err == nil {
				_ = b.client.SendAppState(ctx, appstate.BuildArchive(chatJID, c.Archived, time.Time{}, nil))
			}
		}
		b.emitChats()

	case "logout":
		go b.logoutWhatsApp()
	}
}

func (b *Bridge) handleSendMedia(c Command) {
	ctx := context.Background()
	if b.client == nil || !b.client.IsConnected() {
		b.emit(Event{Type: "error", Message: "Sin conexión a WhatsApp"})
		return
	}
	chatJID, err := types.ParseJID(c.ChatJID)
	if err != nil {
		return
	}
	data, err := os.ReadFile(c.Path)
	if err != nil {
		b.emit(Event{Type: "error", Message: "No se pudo leer el archivo: " + err.Error()})
		return
	}

	kind := c.Kind
	ext := strings.ToLower(filepath.Ext(c.Path))
	if kind == "" {
		switch ext {
		case ".ogg", ".oga", ".opus", ".mp3", ".m4a", ".wav":
			kind = "audio"
		case ".jpg", ".jpeg", ".png", ".gif":
			kind = "image"
		case ".webp":
			kind = "sticker"
		case ".mp4", ".m4v", ".mov", ".mkv":
			kind = "video"
		default:
			kind = "document"
		}
	}

	var waMsg waE2E.Message
	var meta MediaMeta
	meta.Kind = kind
	meta.Filename = filepath.Base(c.Path)
	meta.SizeBytes = int64(len(data))
	meta.DurationSec = c.DurationSec

	switch kind {
	case "audio":
		up, uErr := b.client.Upload(ctx, data, whatsmeow.MediaAudio)
		if uErr != nil {
			b.emit(Event{Type: "error", Message: "Error subiendo audio: " + uErr.Error()})
			return
		}
		audioMime := "audio/ogg; codecs=opus"
		if ext == ".mp3" {
			audioMime = "audio/mpeg"
		} else if ext == ".m4a" {
			audioMime = "audio/mp4"
		}
		waveform := make([]byte, 64)
		for i := range waveform {
			waveform[i] = byte(25 + ((i*19+13)%60))
		}
		dur := uint32(c.DurationSec)
		if dur == 0 {
			dur = 1
		}
		waMsg.AudioMessage = &waE2E.AudioMessage{
			URL:           proto.String(up.URL),
			DirectPath:    proto.String(up.DirectPath),
			MediaKey:      up.MediaKey,
			Mimetype:      proto.String(audioMime),
			FileEncSHA256: up.FileEncSHA256,
			FileSHA256:    up.FileSHA256,
			FileLength:    proto.Uint64(uint64(len(data))),
			PTT:           proto.Bool(true),
			Seconds:       proto.Uint32(dur),
			Waveform:      waveform,
		}
		meta.Mime = audioMime
		meta.MediaType = string(whatsmeow.MediaAudio)

	case "image":
		up, uErr := b.client.Upload(ctx, data, whatsmeow.MediaImage)
		if uErr != nil {
			b.emit(Event{Type: "error", Message: "Error subiendo imagen: " + uErr.Error()})
			return
		}
		imgMime := "image/jpeg"
		if ext == ".png" {
			imgMime = "image/png"
		} else if ext == ".gif" {
			imgMime = "image/gif"
		}
		waMsg.ImageMessage = &waE2E.ImageMessage{
			Caption:       proto.String(c.Caption),
			URL:           proto.String(up.URL),
			DirectPath:    proto.String(up.DirectPath),
			MediaKey:      up.MediaKey,
			Mimetype:      proto.String(imgMime),
			FileEncSHA256: up.FileEncSHA256,
			FileSHA256:    up.FileSHA256,
			FileLength:    proto.Uint64(uint64(len(data))),
		}
		meta.Mime = imgMime
		meta.MediaType = string(whatsmeow.MediaImage)

	case "video":
		up, uErr := b.client.Upload(ctx, data, whatsmeow.MediaVideo)
		if uErr != nil {
			b.emit(Event{Type: "error", Message: "Error subiendo video: " + uErr.Error()})
			return
		}
		waMsg.VideoMessage = &waE2E.VideoMessage{
			Caption:       proto.String(c.Caption),
			URL:           proto.String(up.URL),
			DirectPath:    proto.String(up.DirectPath),
			MediaKey:      up.MediaKey,
			Mimetype:      proto.String("video/mp4"),
			FileEncSHA256: up.FileEncSHA256,
			FileSHA256:    up.FileSHA256,
			FileLength:    proto.Uint64(uint64(len(data))),
		}
		meta.Mime = "video/mp4"
		meta.MediaType = string(whatsmeow.MediaVideo)

	default:
		up, uErr := b.client.Upload(ctx, data, whatsmeow.MediaDocument)
		if uErr != nil {
			b.emit(Event{Type: "error", Message: "Error subiendo archivo: " + uErr.Error()})
			return
		}
		docMime := firstNonEmpty(mime.TypeByExtension(ext), "application/octet-stream")
		waMsg.DocumentMessage = &waE2E.DocumentMessage{
			Caption:       proto.String(c.Caption),
			FileName:      proto.String(filepath.Base(c.Path)),
			URL:           proto.String(up.URL),
			DirectPath:    proto.String(up.DirectPath),
			MediaKey:      up.MediaKey,
			Mimetype:      proto.String(docMime),
			FileEncSHA256: up.FileEncSHA256,
			FileSHA256:    up.FileSHA256,
			FileLength:    proto.Uint64(uint64(len(data))),
		}
		meta.Mime = docMime
		meta.MediaType = string(whatsmeow.MediaDocument)
	}

	resp, err := b.client.SendMessage(ctx, chatJID, &waMsg)
	if err != nil {
		b.emit(Event{Type: "error", Message: "No se pudo enviar adjunto: " + err.Error()})
		return
	}

	// Keep a local cached copy in mediaDir so sent voice notes/images are immediately playable/visible
	cachedPath := filepath.Join(b.mediaDir, resp.ID+extForMedia(meta))
	_ = os.WriteFile(cachedPath, data, 0o600)

	selfJID := ""
	if b.client.Store.ID != nil {
		selfJID = normalizeChatJID(*b.client.Store.ID)
	}
	dto := MessageDTO{
		ID:         resp.ID,
		ChatJID:    c.ChatJID,
		SenderJID:  selfJID,
		SenderName: "Tú",
		Text:       c.Caption,
		Timestamp:  resp.Timestamp.Unix(),
		Outgoing:   true,
		Delivered:  true,
		Media: &MediaDTO{
			Kind:        kind,
			Mime:        meta.Mime,
			Filename:    meta.Filename,
			DurationSec: meta.DurationSec,
			Path:        cachedPath,
			Downloaded:  true,
			SizeBytes:   meta.SizeBytes,
		},
	}
	b.upsertMessage(dto, &meta, false)
	b.emit(Event{Type: "message", ChatJID: c.ChatJID, Msg: &dto})
	b.emitChats()
}

func renderQRHalfBlocks(code string) []string {
	qr, err := qrcode.New(code, qrcode.Low)
	if err != nil {
		return nil
	}
	// Compact 2-module quiet zone so the full QR + instructions always fit cleanly
	qr.DisableBorder = true
	raw := qr.Bitmap()
	rh := len(raw)
	if rh == 0 {
		return nil
	}
	rw := len(raw[0])
	pad := 2
	h := rh + pad*2
	w := rw + pad*2
	bm := make([][]bool, h)
	for y := 0; y < h; y++ {
		bm[y] = make([]bool, w)
		if y >= pad && y < pad+rh {
			copy(bm[y][pad:pad+rw], raw[y-pad])
		}
	}
	rows := make([]string, 0, (h+1)/2)
	for y := 0; y < h; y += 2 {
		var sb strings.Builder
		for x := 0; x < w; x++ {
			top := bm[y][x]
			bot := false
			if y+1 < h {
				bot = bm[y+1][x]
			}
			switch {
			case top && bot:
				sb.WriteRune('█')
			case top && !bot:
				sb.WriteRune('▀')
			case !top && bot:
				sb.WriteRune('▄')
			default:
				sb.WriteRune(' ')
			}
		}
		rows = append(rows, sb.String())
	}
	return rows
}

func boolToInt(v bool) int {
	if v {
		return 1
	}
	return 0
}

func main() {
	dataDir := flag.String("data", "", "Directorio de datos de termi-chat")
	flag.Parse()

	dir := *dataDir
	if dir == "" {
		home, _ := os.UserHomeDir()
		dir = filepath.Join(home, ".local", "share", "termi-chat")
	}
	mediaDir := filepath.Join(dir, "media")
	_ = os.MkdirAll(mediaDir, 0o700)

	b := &Bridge{
		dataDir:     dir,
		mediaDir:    mediaDir,
		outEnc:      json.NewEncoder(os.Stdout),
		waState:     "none",
		contacts:    make(map[string]string),
		groups:      make(map[string]string),
		presences:   make(map[string]presenceInfo),
		typing:      make(map[string]string),
		subscribed:  make(map[string]bool),
		downloading: make(map[string]bool),
	}

	if err := b.initDB(); err != nil {
		b.emit(Event{Type: "error", Message: "Error iniciando DB local: " + err.Error()})
		os.Exit(1)
	}
	defer b.db.Close()

	b.tg = newTelegramManager(b)

	// Configure WhatsApp device identity
	store.DeviceProps.Os = proto.String("termi-chat")
	store.DeviceProps.PlatformType = waCompanionReg.DeviceProps_DESKTOP.Enum()
	store.DeviceProps.RequireFullSync = proto.Bool(false)

	ctx := context.Background()
	sessionPath := filepath.Join(dir, "session.db")
	container, err := sqlstore.New(ctx, "sqlite3", "file:"+sessionPath+"?_foreign_keys=on&_busy_timeout=5000", waLog.Noop)
	if err != nil {
		b.emit(Event{Type: "error", Message: "Error abriendo sesión WhatsApp: " + err.Error()})
		os.Exit(1)
	}
	b.waContainer = container
	deviceStore, err := container.GetFirstDevice(ctx)
	if err != nil {
		b.emit(Event{Type: "error", Message: "Error obteniendo dispositivo: " + err.Error()})
		os.Exit(1)
	}

	b.client = whatsmeow.NewClient(deviceStore, waLog.Noop)
	b.client.AddEventHandler(b.handleEvent)

	// Emit cached chats immediately so UI opens instantaneously!
	b.emitChats()

	// Start stdin command reader loop
	go func() {
		scanner := bufio.NewScanner(os.Stdin)
		scanner.Buffer(make([]byte, 1024*1024), 4*1024*1024)
		for scanner.Scan() {
			line := strings.TrimSpace(scanner.Text())
			if line == "" {
				continue
			}
			var cmd Command
			if err := json.Unmarshal([]byte(line), &cmd); err == nil {
				b.handleCommand(cmd)
			}
		}
		if b.client != nil {
			b.client.Disconnect()
		}
		if b.tg != nil {
			b.tg.stop()
		}
		os.Exit(0)
	}()

	// Auto-connect any already-linked accounts (WhatsApp, Telegram, or both!)
	hasWA := b.client.Store.ID != nil
	hasTG := b.tg.hasSavedSession()

	if hasWA {
		go b.startWhatsApp(false)
	}
	if hasTG {
		go b.tg.startWithConfig(0, "", "")
	}
	if !hasWA && !hasTG {
		// Neither account linked yet: emit accounts (both "none") so UI opens Account Setup
		b.emitAccounts()
	}

	sigCh := make(chan os.Signal, 1)
	signal.Notify(sigCh, os.Interrupt, syscall.SIGTERM)
	<-sigCh
	if b.client != nil {
		b.client.Disconnect()
	}
	if b.tg != nil {
		b.tg.stop()
	}
}
