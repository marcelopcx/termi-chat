package main

import (
	"context"
	"database/sql"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"math/rand"
	"mime"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/gotd/td/session"
	"github.com/gotd/td/telegram"
	"github.com/gotd/td/telegram/auth"
	"github.com/gotd/td/telegram/downloader"
	"github.com/gotd/td/telegram/uploader"
	"github.com/gotd/td/tg"
)

type TGConfig struct {
	APIID   int    `json:"api_id"`
	APIHash string `json:"api_hash"`
	Phone   string `json:"phone"`
}

type tgPeerRecord struct {
	PeerType    string // "u", "c", "ch"
	PeerID      int64
	AccessHash  int64
	IsChannel   bool
	IsMegagroup bool
}

type TelegramManager struct {
	b *Bridge

	mu     sync.RWMutex
	cfg    TGConfig
	cancel context.CancelFunc
	api    *tg.Client
	selfID int64
	online bool
	state  string
	label  string

	codeCh chan string
	passCh chan string
	randID atomic.Int64

	peersMu sync.RWMutex
	peers   map[string]tgPeerRecord
	names   map[string]string
}

func newTelegramManager(b *Bridge) *TelegramManager {
	tm := &TelegramManager{
		b:      b,
		state:  "none",
		codeCh: make(chan string, 4),
		passCh: make(chan string, 4),
		peers:  make(map[string]tgPeerRecord),
		names:  make(map[string]string),
	}
	tm.randID.Store(time.Now().UnixNano())
	tm.loadConfig()
	tm.loadPeersFromDB()
	return tm
}

func isTelegramJID(jid string) bool {
	return strings.HasPrefix(jid, "tg:")
}

func tgConfigPath(dataDir string) string {
	return filepath.Join(dataDir, "tg_config.json")
}

func tgSessionPath(dataDir string) string {
	return filepath.Join(dataDir, "tg_session.json")
}

func (t *TelegramManager) loadConfig() {
	raw, err := os.ReadFile(tgConfigPath(t.b.dataDir))
	if err == nil {
		var cfg TGConfig
		if json.Unmarshal(raw, &cfg) == nil {
			t.cfg = cfg
		}
	}
	if t.cfg.APIID == 0 {
		if envID := strings.TrimSpace(os.Getenv("TERMI_CHAT_TG_API_ID")); envID != "" {
			if v, err := strconv.Atoi(envID); err == nil && v > 0 {
				t.cfg.APIID = v
			}
		}
	}
	if t.cfg.APIHash == "" {
		if envHash := strings.TrimSpace(os.Getenv("TERMI_CHAT_TG_API_HASH")); envHash != "" {
			t.cfg.APIHash = envHash
		}
	}
}

func (t *TelegramManager) saveConfig(cfg TGConfig) error {
	t.mu.Lock()
	t.cfg = cfg
	t.mu.Unlock()
	raw, err := json.MarshalIndent(cfg, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(tgConfigPath(t.b.dataDir), raw, 0o600)
}

func (t *TelegramManager) hasSavedSession() bool {
	t.mu.RLock()
	hasCfg := t.cfg.APIID > 0 && strings.TrimSpace(t.cfg.APIHash) != ""
	t.mu.RUnlock()
	if !hasCfg {
		return false
	}
	info, err := os.Stat(tgSessionPath(t.b.dataDir))
	return err == nil && info.Size() > 16
}

func (t *TelegramManager) statusDTO() AccountStatusDTO {
	t.mu.RLock()
	defer t.mu.RUnlock()
	return AccountStatusDTO{
		State: t.state,
		Label: t.label,
		Phone: t.cfg.Phone,
	}
}

func (t *TelegramManager) setState(state, label string) {
	t.mu.Lock()
	t.state = state
	if label != "" || state == "none" {
		t.label = label
	}
	t.online = state == "online"
	t.mu.Unlock()
	t.b.emitAccounts()
}

func (t *TelegramManager) loadPeersFromDB() {
	if t.b.db == nil {
		return
	}
	rows, err := t.b.db.Query(`SELECT jid, peer_type, peer_id, access_hash, is_channel, is_megagroup FROM tg_peers`)
	if err != nil {
		return
	}
	defer rows.Close()
	t.peersMu.Lock()
	defer t.peersMu.Unlock()
	for rows.Next() {
		var jid, pt string
		var pid, ah int64
		var isCh, isMg int
		if rows.Scan(&jid, &pt, &pid, &ah, &isCh, &isMg) == nil {
			t.peers[jid] = tgPeerRecord{
				PeerType:    pt,
				PeerID:      pid,
				AccessHash:  ah,
				IsChannel:   isCh != 0,
				IsMegagroup: isMg != 0,
			}
		}
	}
}

func (t *TelegramManager) savePeer(jid string, rec tgPeerRecord, name string) {
	t.peersMu.Lock()
	t.peers[jid] = rec
	if strings.TrimSpace(name) != "" {
		t.names[jid] = strings.TrimSpace(name)
	}
	t.peersMu.Unlock()

	if t.b.db != nil {
		_, _ = t.b.db.Exec(`
			INSERT INTO tg_peers (jid, peer_type, peer_id, access_hash, is_channel, is_megagroup)
			VALUES (?, ?, ?, ?, ?, ?)
			ON CONFLICT(jid) DO UPDATE SET
				access_hash = CASE WHEN excluded.access_hash != 0 THEN excluded.access_hash ELSE tg_peers.access_hash END,
				is_channel = excluded.is_channel,
				is_megagroup = excluded.is_megagroup
		`, jid, rec.PeerType, rec.PeerID, rec.AccessHash, boolToInt(rec.IsChannel), boolToInt(rec.IsMegagroup))
	}
}

func (t *TelegramManager) resolveName(jid string) string {
	t.peersMu.RLock()
	n := t.names[jid]
	t.peersMu.RUnlock()
	return n
}

func (t *TelegramManager) inputPeerFor(jid string) (tg.InputPeerClass, tgPeerRecord, bool) {
	t.peersMu.RLock()
	rec, ok := t.peers[jid]
	t.peersMu.RUnlock()
	if !ok {
		return nil, tgPeerRecord{}, false
	}
	switch rec.PeerType {
	case "u":
		return &tg.InputPeerUser{UserID: rec.PeerID, AccessHash: rec.AccessHash}, rec, true
	case "c":
		return &tg.InputPeerChat{ChatID: rec.PeerID}, rec, true
	case "ch":
		return &tg.InputPeerChannel{ChannelID: rec.PeerID, AccessHash: rec.AccessHash}, rec, true
	default:
		return nil, tgPeerRecord{}, false
	}
}

func tgJIDFromPeer(p tg.PeerClass) string {
	switch v := p.(type) {
	case *tg.PeerUser:
		return fmt.Sprintf("tg:u:%d", v.UserID)
	case *tg.PeerChat:
		return fmt.Sprintf("tg:c:%d", v.ChatID)
	case *tg.PeerChannel:
		return fmt.Sprintf("tg:ch:%d", v.ChannelID)
	default:
		return ""
	}
}

func tgUserDisplayName(u *tg.User) string {
	if u == nil {
		return ""
	}
	if u.Self {
		return "Mensajes guardados"
	}
	full := strings.TrimSpace(u.FirstName + " " + u.LastName)
	if full != "" {
		return full
	}
	if u.Username != "" {
		return "@" + u.Username
	}
	if u.Phone != "" {
		return "+" + strings.TrimPrefix(u.Phone, "+")
	}
	return fmt.Sprintf("Usuario %d", u.ID)
}

func (t *TelegramManager) ingestEntities(users []tg.UserClass, chats []tg.ChatClass) {
	for _, uc := range users {
		u, ok := uc.(*tg.User)
		if !ok || u == nil {
			continue
		}
		jid := fmt.Sprintf("tg:u:%d", u.ID)
		t.savePeer(jid, tgPeerRecord{
			PeerType:   "u",
			PeerID:     u.ID,
			AccessHash: u.AccessHash,
		}, tgUserDisplayName(u))

		// Update online status from user status
		if u.Status != nil {
			online := false
			lastSeen := int64(0)
			switch st := u.Status.(type) {
			case *tg.UserStatusOnline:
				online = true
			case *tg.UserStatusOffline:
				lastSeen = int64(st.WasOnline)
			}
			t.b.stateMu.Lock()
			t.b.presences[jid] = presenceInfo{Online: online, LastSeen: lastSeen}
			t.b.stateMu.Unlock()
		}
	}

	for _, cc := range chats {
		switch c := cc.(type) {
		case *tg.Chat:
			jid := fmt.Sprintf("tg:c:%d", c.ID)
			t.savePeer(jid, tgPeerRecord{
				PeerType: "c",
				PeerID:   c.ID,
			}, c.Title)
		case *tg.Channel:
			jid := fmt.Sprintf("tg:ch:%d", c.ID)
			t.savePeer(jid, tgPeerRecord{
				PeerType:    "ch",
				PeerID:      c.ID,
				AccessHash:  c.AccessHash,
				IsChannel:   true,
				IsMegagroup: c.Megagroup,
			}, c.Title)
		}
	}
}

func (t *TelegramManager) startWithConfig(apiID int, apiHash, phone string) {
	t.mu.Lock()
	if t.cancel != nil {
		t.cancel()
		t.cancel = nil
	}
	if apiID > 0 {
		t.cfg.APIID = apiID
	}
	if strings.TrimSpace(apiHash) != "" {
		t.cfg.APIHash = strings.TrimSpace(apiHash)
	}
	if strings.TrimSpace(phone) != "" {
		t.cfg.Phone = strings.TrimSpace(phone)
	}
	cfg := t.cfg
	// Drain stale auth channels
	for len(t.codeCh) > 0 {
		<-t.codeCh
	}
	for len(t.passCh) > 0 {
		<-t.passCh
	}
	t.mu.Unlock()

	if cfg.APIID <= 0 || cfg.APIHash == "" {
		t.b.emit(Event{Type: "error", Message: "Telegram requiere API ID y API Hash (my.telegram.org)"})
		t.setState("none", "")
		return
	}
	_ = t.saveConfig(cfg)

	ctx, cancel := context.WithCancel(context.Background())
	t.mu.Lock()
	t.cancel = cancel
	t.mu.Unlock()

	t.setState("connecting", cfg.Phone)
	go t.runLoop(ctx, cfg)
}

func (t *TelegramManager) submitCode(code string) {
	code = strings.TrimSpace(code)
	if code == "" {
		return
	}
	select {
	case t.codeCh <- code:
	default:
	}
}

func (t *TelegramManager) submitPassword(pass string) {
	select {
	case t.passCh <- pass:
	default:
	}
}

func (t *TelegramManager) logout() {
	t.mu.Lock()
	api := t.api
	cancel := t.cancel
	t.cancel = nil
	t.api = nil
	t.online = false
	t.mu.Unlock()

	if api != nil {
		ctx, c := context.WithTimeout(context.Background(), 5*time.Second)
		_, _ = api.AuthLogOut(ctx)
		c()
	}
	if cancel != nil {
		cancel()
	}
	_ = os.Remove(tgSessionPath(t.b.dataDir))
	if t.b.db != nil {
		_, _ = t.b.db.Exec(`DELETE FROM chats WHERE jid LIKE 'tg:%'`)
		_, _ = t.b.db.Exec(`DELETE FROM messages WHERE chat_jid LIKE 'tg:%'`)
		_, _ = t.b.db.Exec(`DELETE FROM reactions WHERE chat_jid LIKE 'tg:%'`)
		_, _ = t.b.db.Exec(`DELETE FROM tg_peers`)
	}
	t.setState("none", "")
	t.b.emitChats()
}

func (t *TelegramManager) stop() {
	t.mu.Lock()
	cancel := t.cancel
	t.cancel = nil
	t.mu.Unlock()
	if cancel != nil {
		cancel()
	}
}

func (t *TelegramManager) runLoop(ctx context.Context, cfg TGConfig) {
	dispatcher := tg.NewUpdateDispatcher()
	t.registerDispatcher(dispatcher)

	client := telegram.NewClient(cfg.APIID, cfg.APIHash, telegram.Options{
		SessionStorage: &session.FileStorage{Path: tgSessionPath(t.b.dataDir)},
		UpdateHandler:  dispatcher,
		Device: telegram.DeviceConfig{
			DeviceModel:    "termi-chat",
			SystemVersion:  "macOS/Linux",
			AppVersion:     "0.2.0",
			SystemLangCode: "es",
			LangCode:       "es",
		},
	})

	err := client.Run(ctx, func(ctx context.Context) error {
		api := client.API()
		t.mu.Lock()
		t.api = api
		t.mu.Unlock()

		status, err := client.Auth().Status(ctx)
		if err != nil {
			return err
		}
		if !status.Authorized {
			if strings.TrimSpace(cfg.Phone) == "" {
				t.setState("none", "")
				return errors.New("se requiere número de teléfono para vincular Telegram")
			}
			sent, err := client.Auth().SendCode(ctx, cfg.Phone, auth.SendCodeOptions{})
			if err != nil {
				return fmt.Errorf("error enviando código Telegram: %w", err)
			}
			switch s := sent.(type) {
			case *tg.AuthSentCode:
				codeHash := s.PhoneCodeHash
				t.setState("need_code", cfg.Phone)
				for {
					select {
					case <-ctx.Done():
						return ctx.Err()
					case code := <-t.codeCh:
						_, err = client.Auth().SignIn(ctx, cfg.Phone, code, codeHash)
						if err == nil {
							goto authorized
						}
						if errors.Is(err, auth.ErrPasswordAuthNeeded) {
							t.setState("need_password", cfg.Phone)
							for {
								select {
								case <-ctx.Done():
									return ctx.Err()
								case pass := <-t.passCh:
									_, err = client.Auth().Password(ctx, pass)
									if err == nil {
										goto authorized
									}
									t.b.emit(Event{Type: "error", Message: "Contraseña 2FA de Telegram incorrecta: " + err.Error()})
									t.setState("need_password", cfg.Phone)
								}
							}
						}
						t.b.emit(Event{Type: "error", Message: "Código de Telegram inválido: " + err.Error()})
						t.setState("need_code", cfg.Phone)
					}
				}
			case *tg.AuthSentCodeSuccess:
				// Already authorized
			}
		}

	authorized:
		self, err := client.Self(ctx)
		if err != nil {
			return err
		}
		label := ""
		if self.Username != "" {
			label = "@" + self.Username
		} else if self.FirstName != "" {
			label = strings.TrimSpace(self.FirstName + " " + self.LastName)
		} else if self.Phone != "" {
			label = "+" + strings.TrimPrefix(self.Phone, "+")
		}
		t.mu.Lock()
		t.selfID = self.ID
		t.mu.Unlock()
		t.setState("online", label)

		// Sync active + archived dialogs in background
		go func() {
			t.syncDialogs(ctx, 0)
			t.syncDialogs(ctx, 1)
			t.b.emitChats()
		}()

		<-ctx.Done()
		return ctx.Err()
	})

	t.mu.Lock()
	t.api = nil
	t.online = false
	t.mu.Unlock()

	if err != nil && !errors.Is(err, context.Canceled) {
		t.b.emit(Event{Type: "error", Message: "Telegram: " + err.Error()})
		if t.hasSavedSession() {
			t.setState("offline", "")
		} else {
			t.setState("none", "")
		}
	}
}

func (t *TelegramManager) registerDispatcher(d tg.UpdateDispatcher) {
	d.OnNewMessage(func(ctx context.Context, e tg.Entities, u *tg.UpdateNewMessage) error {
		t.ingestEntitiesMap(e)
		if msg, ok := u.Message.(*tg.Message); ok {
			t.handleIncomingMessage(msg, true)
		}
		return nil
	})
	d.OnNewChannelMessage(func(ctx context.Context, e tg.Entities, u *tg.UpdateNewChannelMessage) error {
		t.ingestEntitiesMap(e)
		if msg, ok := u.Message.(*tg.Message); ok {
			t.handleIncomingMessage(msg, true)
		}
		return nil
	})
	d.OnEditMessage(func(ctx context.Context, e tg.Entities, u *tg.UpdateEditMessage) error {
		t.ingestEntitiesMap(e)
		if msg, ok := u.Message.(*tg.Message); ok {
			t.handleIncomingMessage(msg, false)
		}
		return nil
	})
	d.OnEditChannelMessage(func(ctx context.Context, e tg.Entities, u *tg.UpdateEditChannelMessage) error {
		t.ingestEntitiesMap(e)
		if msg, ok := u.Message.(*tg.Message); ok {
			t.handleIncomingMessage(msg, false)
		}
		return nil
	})
	d.OnDeleteMessages(func(ctx context.Context, e tg.Entities, u *tg.UpdateDeleteMessages) error {
		for _, id := range u.Messages {
			_, _ = t.b.db.Exec(`DELETE FROM messages WHERE chat_jid LIKE 'tg:%' AND id = ?`, strconv.Itoa(id))
		}
		t.b.stateMu.RLock()
		active := t.b.activeChat
		t.b.stateMu.RUnlock()
		if isTelegramJID(active) {
			t.b.emitMessages(active, 80)
		}
		t.b.emitChats()
		return nil
	})
	d.OnDeleteChannelMessages(func(ctx context.Context, e tg.Entities, u *tg.UpdateDeleteChannelMessages) error {
		chatJID := fmt.Sprintf("tg:ch:%d", u.ChannelID)
		for _, id := range u.Messages {
			_, _ = t.b.db.Exec(`DELETE FROM messages WHERE chat_jid = ? AND id = ?`, chatJID, strconv.Itoa(id))
		}
		t.b.stateMu.RLock()
		active := t.b.activeChat
		t.b.stateMu.RUnlock()
		if active == chatJID {
			t.b.emitMessages(chatJID, 80)
		}
		t.b.emitChats()
		return nil
	})
	d.OnReadHistoryOutbox(func(ctx context.Context, e tg.Entities, u *tg.UpdateReadHistoryOutbox) error {
		chatJID := tgJIDFromPeer(u.Peer)
		if chatJID == "" {
			return nil
		}
		t.markOutboxReadUpTo(chatJID, u.MaxID)
		return nil
	})
	d.OnReadChannelOutbox(func(ctx context.Context, e tg.Entities, u *tg.UpdateReadChannelOutbox) error {
		chatJID := fmt.Sprintf("tg:ch:%d", u.ChannelID)
		t.markOutboxReadUpTo(chatJID, u.MaxID)
		return nil
	})
	d.OnUserTyping(func(ctx context.Context, e tg.Entities, u *tg.UpdateUserTyping) error {
		chatJID := fmt.Sprintf("tg:u:%d", u.UserID)
		t.handleTypingAction(chatJID, t.resolveName(chatJID), u.Action)
		return nil
	})
	d.OnChatUserTyping(func(ctx context.Context, e tg.Entities, u *tg.UpdateChatUserTyping) error {
		chatJID := fmt.Sprintf("tg:c:%d", u.ChatID)
		senderJID := tgJIDFromPeer(u.FromID)
		t.handleTypingAction(chatJID, t.resolveName(senderJID), u.Action)
		return nil
	})
	d.OnUserStatus(func(ctx context.Context, e tg.Entities, u *tg.UpdateUserStatus) error {
		chatJID := fmt.Sprintf("tg:u:%d", u.UserID)
		online := false
		lastSeen := int64(0)
		switch st := u.Status.(type) {
		case *tg.UserStatusOnline:
			online = true
		case *tg.UserStatusOffline:
			lastSeen = int64(st.WasOnline)
		}
		t.b.stateMu.Lock()
		t.b.presences[chatJID] = presenceInfo{Online: online, LastSeen: lastSeen}
		t.b.stateMu.Unlock()
		t.b.emit(Event{Type: "presence", ChatJID: chatJID, Online: online, LastSeen: lastSeen})
		return nil
	})
}

func (t *TelegramManager) ingestEntitiesMap(e tg.Entities) {
	users := make([]tg.UserClass, 0, len(e.Users))
	for _, u := range e.Users {
		users = append(users, u)
	}
	chats := make([]tg.ChatClass, 0, len(e.Chats)+len(e.Channels))
	for _, c := range e.Chats {
		chats = append(chats, c)
	}
	for _, ch := range e.Channels {
		chats = append(chats, ch)
	}
	t.ingestEntities(users, chats)
}

func (t *TelegramManager) markOutboxReadUpTo(chatJID string, maxID int) {
	rows, err := t.b.db.Query(`SELECT id FROM messages WHERE chat_jid = ? AND outgoing = 1 AND is_read = 0`, chatJID)
	if err != nil {
		return
	}
	var ids []string
	for rows.Next() {
		var idStr string
		if rows.Scan(&idStr) == nil {
			if n, err := strconv.Atoi(idStr); err == nil && n <= maxID {
				ids = append(ids, idStr)
			}
		}
	}
	rows.Close()
	for _, idStr := range ids {
		_, _ = t.b.db.Exec(`UPDATE messages SET is_read = 1, is_delivered = 1 WHERE chat_jid = ? AND id = ?`, chatJID, idStr)
	}
	if len(ids) > 0 {
		_, _ = t.b.db.Exec(`UPDATE chats SET last_read = 1 WHERE jid = ? AND last_outgoing = 1`, chatJID)
		t.b.emit(Event{Type: "receipt", ChatJID: chatJID, MsgIDs: ids, Read: true})
	}
}

func (t *TelegramManager) handleTypingAction(chatJID, senderName string, action tg.SendMessageActionClass) {
	state := "composing"
	switch action.(type) {
	case *tg.SendMessageCancelAction:
		state = "paused"
	case *tg.SendMessageRecordAudioAction, *tg.SendMessageRecordRoundAction:
		state = "recording"
	}
	t.b.stateMu.Lock()
	if state == "paused" {
		delete(t.b.typing, chatJID)
	} else {
		t.b.typing[chatJID] = state
	}
	t.b.stateMu.Unlock()
	t.b.emit(Event{Type: "typing", ChatJID: chatJID, SenderName: senderName, TypingState: state})
}

func (t *TelegramManager) syncDialogs(ctx context.Context, folderID int) {
	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}

	req := &tg.MessagesGetDialogsRequest{
		OffsetPeer: &tg.InputPeerEmpty{},
		Limit:      80,
	}
	if folderID > 0 {
		req.SetFolderID(folderID)
	}
	res, err := api.MessagesGetDialogs(ctx, req)
	if err != nil {
		return
	}

	var dialogs []tg.DialogClass
	var messages []tg.MessageClass
	var chats []tg.ChatClass
	var users []tg.UserClass

	switch v := res.(type) {
	case *tg.MessagesDialogs:
		dialogs, messages, chats, users = v.Dialogs, v.Messages, v.Chats, v.Users
	case *tg.MessagesDialogsSlice:
		dialogs, messages, chats, users = v.Dialogs, v.Messages, v.Chats, v.Users
	default:
		return
	}

	t.ingestEntities(users, chats)

	// Index top messages by (chatJID, msgID)
	topMsgs := map[string]*tg.Message{}
	for _, mc := range messages {
		if m, ok := mc.(*tg.Message); ok {
			jid := tgJIDFromPeer(m.PeerID)
			if jid != "" {
				topMsgs[jid] = m
			}
		}
	}

	now := int(time.Now().Unix())
	for _, dc := range dialogs {
		d, ok := dc.(*tg.Dialog)
		if !ok {
			continue
		}
		chatJID := tgJIDFromPeer(d.Peer)
		if chatJID == "" {
			continue
		}
		name := firstNonEmpty(t.resolveName(chatJID), chatJID)
		isGroup := strings.HasPrefix(chatJID, "tg:c:") || strings.HasPrefix(chatJID, "tg:ch:")
		isPinned := d.Pinned
		isArchived := folderID == 1 || d.FolderID == 1
		isMuted := d.NotifySettings.MuteUntil > now
		unread := d.UnreadCount
		lastTS := int64(0)
		lastPreview := ""
		lastOut := false
		lastRead := false

		if tm, ok := topMsgs[chatJID]; ok {
			lastTS = int64(tm.Date)
			dto, meta := t.convertMessage(tm, d.ReadOutboxMaxID)
			lastPreview = previewForMessage(dto.Text, meta)
			lastOut = dto.Outgoing
			lastRead = dto.Read
			t.b.upsertMessage(dto, meta, false)
		}

		_, _ = t.b.db.Exec(`
			INSERT INTO chats (jid, platform, name, is_group, is_pinned, is_muted, is_archived, unread, last_ts, last_preview, last_outgoing, last_read)
			VALUES (?, 'telegram', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
			ON CONFLICT(jid) DO UPDATE SET
				platform = 'telegram',
				name = CASE WHEN excluded.name != '' AND excluded.name != chats.jid THEN excluded.name ELSE chats.name END,
				is_group = excluded.is_group,
				is_pinned = excluded.is_pinned,
				is_muted = excluded.is_muted,
				is_archived = excluded.is_archived,
				unread = excluded.unread,
				last_ts = MAX(chats.last_ts, excluded.last_ts),
				last_preview = CASE WHEN excluded.last_ts >= chats.last_ts AND excluded.last_preview != '' THEN excluded.last_preview ELSE chats.last_preview END,
				last_outgoing = CASE WHEN excluded.last_ts >= chats.last_ts THEN excluded.last_outgoing ELSE chats.last_outgoing END,
				last_read = CASE WHEN excluded.last_ts >= chats.last_ts THEN excluded.last_read ELSE chats.last_read END
		`, chatJID, name, boolToInt(isGroup), boolToInt(isPinned), boolToInt(isMuted), boolToInt(isArchived), unread, lastTS, lastPreview, boolToInt(lastOut), boolToInt(lastRead))
	}
}

func (t *TelegramManager) loadHistory(chatJID string, limit int) {
	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}
	peer, _, ok := t.inputPeerFor(chatJID)
	if !ok {
		return
	}
	if limit <= 0 || limit > 80 {
		limit = 60
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()

	res, err := api.MessagesGetHistory(ctx, &tg.MessagesGetHistoryRequest{
		Peer:  peer,
		Limit: limit,
	})
	if err != nil {
		return
	}

	var msgs []tg.MessageClass
	switch v := res.(type) {
	case *tg.MessagesMessages:
		t.ingestEntities(v.Users, v.Chats)
		msgs = v.Messages
	case *tg.MessagesMessagesSlice:
		t.ingestEntities(v.Users, v.Chats)
		msgs = v.Messages
	case *tg.MessagesChannelMessages:
		t.ingestEntities(v.Users, v.Chats)
		msgs = v.Messages
	default:
		return
	}

	for _, mc := range msgs {
		m, ok := mc.(*tg.Message)
		if !ok {
			continue
		}
		dto, meta := t.convertMessage(m, 0)
		if dto.Text == "" && meta == nil {
			continue
		}
		t.b.upsertMessage(dto, meta, false)
		t.syncReactionsForMessage(chatJID, dto.ID, m)
	}

	// Only re-emit if still viewing this chat
	t.b.stateMu.RLock()
	active := t.b.activeChat
	t.b.stateMu.RUnlock()
	if active == chatJID {
		t.b.emitMessages(chatJID, limit)
	}
}

func (t *TelegramManager) syncReactionsForMessage(chatJID, msgID string, m *tg.Message) {
	if m == nil || len(m.Reactions.Results) == 0 {
		return
	}
	_, _ = t.b.db.Exec(`DELETE FROM reactions WHERE chat_jid = ? AND msg_id = ?`, chatJID, msgID)
	for i, rc := range m.Reactions.Results {
		em, ok := rc.Reaction.(*tg.ReactionEmoji)
		if !ok || em.Emoticon == "" {
			continue
		}
		_, chosen := rc.GetChosenOrder()
		for k := 0; k < rc.Count && k < 10; k++ {
			isMine := chosen && k == 0
			sender := fmt.Sprintf("tg_r_%d_%d", i, k)
			if isMine {
				sender = "me"
			}
			_, _ = t.b.db.Exec(`INSERT OR REPLACE INTO reactions (chat_jid, msg_id, sender_jid, emoji, is_mine) VALUES (?, ?, ?, ?, ?)`,
				chatJID, msgID, sender, em.Emoticon, boolToInt(isMine))
		}
	}
}

func (t *TelegramManager) handleIncomingMessage(m *tg.Message, incrementUnread bool) {
	if m == nil {
		return
	}
	dto, meta := t.convertMessage(m, 0)
	if dto.ChatJID == "" || (dto.Text == "" && meta == nil) {
		return
	}
	t.b.upsertMessage(dto, meta, incrementUnread)
	t.syncReactionsForMessage(dto.ChatJID, dto.ID, m)
	t.b.emit(Event{Type: "message", ChatJID: dto.ChatJID, Msg: &dto})
	t.b.emitChats()

	if meta != nil && (meta.Kind == "sticker" || meta.Kind == "image" || meta.Kind == "audio" || meta.Kind == "ptv") &&
		(meta.SizeBytes == 0 || meta.SizeBytes <= 6*1024*1024) {
		go t.downloadMedia(dto.ChatJID, dto.ID)
	}
}

func unpackTelegramWaveform(raw []byte, bars int) []int {
	if len(raw) == 0 || bars <= 0 {
		return nil
	}
	totalBits := len(raw) * 8
	numSamples := totalBits / 5
	if numSamples == 0 {
		return nil
	}
	samples := make([]int, numSamples)
	for i := 0; i < numSamples; i++ {
		bitPos := i * 5
		byteIdx := bitPos / 8
		bitOff := uint(bitPos % 8)
		var val uint16 = uint16(raw[byteIdx])
		if byteIdx+1 < len(raw) {
			val |= uint16(raw[byteIdx+1]) << 8
		}
		samples[i] = int((val >> bitOff) & 0x1F) // 0..31
	}

	out := make([]int, bars)
	for i := 0; i < bars; i++ {
		start := (i * len(samples)) / bars
		end := ((i + 1) * len(samples)) / bars
		if end <= start {
			end = start + 1
		}
		if end > len(samples) {
			end = len(samples)
		}
		sum := 0
		for j := start; j < end; j++ {
			sum += samples[j]
		}
		avg := sum / (end - start)
		lvl := (avg * 7) / 31
		if lvl < 0 {
			lvl = 0
		}
		if lvl > 7 {
			lvl = 7
		}
		out[i] = lvl
	}
	return out
}

func (t *TelegramManager) convertMessage(m *tg.Message, readOutboxMaxID int) (MessageDTO, *MediaMeta) {
	chatJID := tgJIDFromPeer(m.PeerID)
	senderJID := chatJID
	if m.FromID != nil {
		if sj := tgJIDFromPeer(m.FromID); sj != "" {
			senderJID = sj
		}
	}
	if m.Out {
		t.mu.RLock()
		if t.selfID != 0 {
			senderJID = fmt.Sprintf("tg:u:%d", t.selfID)
		}
		t.mu.RUnlock()
	}

	senderName := t.resolveName(senderJID)
	if m.Out {
		senderName = "Tú"
	} else if senderName == "" {
		senderName = t.resolveName(chatJID)
	}

	var quotedID, quotedSender, quotedText string
	if m.ReplyTo != nil {
		if rh, ok := m.ReplyTo.(*tg.MessageReplyHeader); ok && rh.ReplyToMsgID > 0 {
			quotedID = strconv.Itoa(rh.ReplyToMsgID)
			var qs, qt string
			_ = t.b.db.QueryRow(`SELECT sender_name, text FROM messages WHERE chat_jid = ? AND id = ?`, chatJID, quotedID).Scan(&qs, &qt)
			quotedSender = qs
			quotedText = qt
		}
	}

	var meta *MediaMeta
	if m.Media != nil {
		switch med := m.Media.(type) {
		case *tg.MessageMediaPhoto:
			if ph, ok := med.Photo.(*tg.Photo); ok {
				thumbType := "x"
				var bestSize int64
				for _, sz := range ph.Sizes {
					switch s := sz.(type) {
					case *tg.PhotoSize:
						if int64(s.Size) >= bestSize {
							bestSize = int64(s.Size)
							thumbType = s.Type
						}
					case *tg.PhotoSizeProgressive:
						if len(s.Sizes) > 0 {
							last := int64(s.Sizes[len(s.Sizes)-1])
							if last >= bestSize {
								bestSize = last
								thumbType = s.Type
							}
						}
					}
				}
				meta = &MediaMeta{
					Kind:         "image",
					Mime:         "image/jpeg",
					SizeBytes:    bestSize,
					TgPhotoID:    ph.ID,
					TgPhotoHash:  ph.AccessHash,
					TgPhotoRef:   base64.StdEncoding.EncodeToString(ph.FileReference),
					TgPhotoThumb: thumbType,
				}
			}

		case *tg.MessageMediaDocument:
			if doc, ok := med.Document.(*tg.Document); ok {
				kind := "document"
				filename := ""
				dur := 0
				var waveform []int
				isSticker := false
				isVoice := false
				isVideo := false
				isRound := false
				for _, attr := range doc.Attributes {
					switch a := attr.(type) {
					case *tg.DocumentAttributeFilename:
						filename = a.FileName
					case *tg.DocumentAttributeSticker:
						isSticker = true
					case *tg.DocumentAttributeAudio:
						dur = a.Duration
						if a.Voice {
							isVoice = true
						}
						if wf, ok := a.GetWaveform(); ok && len(wf) > 0 {
							waveform = unpackTelegramWaveform(wf, 20)
						}
					case *tg.DocumentAttributeVideo:
						isVideo = true
						if a.RoundMessage {
							isRound = true
						}
						if a.Duration > 0 {
							dur = int(a.Duration + 0.5)
						}
					}
				}
				switch {
				case isVoice:
					kind = "audio"
				case isRound:
					kind = "ptv"
				case isSticker:
					kind = "sticker"
				case isVideo || strings.HasPrefix(doc.MimeType, "video/"):
					kind = "video"
				case strings.HasPrefix(doc.MimeType, "image/"):
					kind = "image"
				case strings.HasPrefix(doc.MimeType, "audio/"):
					kind = "audio"
				}
				meta = &MediaMeta{
					Kind:        kind,
					Mime:        firstNonEmpty(doc.MimeType, "application/octet-stream"),
					Filename:    filename,
					DurationSec: dur,
					Waveform:    waveform,
					SizeBytes:   doc.Size,
					TgDocID:     doc.ID,
					TgDocHash:   doc.AccessHash,
					TgDocRef:    base64.StdEncoding.EncodeToString(doc.FileReference),
				}
			}
		}
	}

	dto := MessageDTO{
		ID:           strconv.Itoa(m.ID),
		ChatJID:      chatJID,
		SenderJID:    senderJID,
		SenderName:   senderName,
		Text:         m.Message,
		Timestamp:    int64(m.Date),
		Outgoing:     m.Out,
		Delivered:    m.Out,
		Read:         m.Out && readOutboxMaxID > 0 && m.ID <= readOutboxMaxID,
		Edited:       m.EditDate > 0,
		QuotedID:     quotedID,
		QuotedSender: quotedSender,
		QuotedText:   quotedText,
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
	return dto, meta
}

func (t *TelegramManager) downloadMedia(chatJID, msgID string) {
	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}

	key := chatJID + ":" + msgID
	t.b.stateMu.Lock()
	if t.b.downloading[key] {
		t.b.stateMu.Unlock()
		return
	}
	t.b.downloading[key] = true
	t.b.stateMu.Unlock()

	defer func() {
		t.b.stateMu.Lock()
		delete(t.b.downloading, key)
		t.b.stateMu.Unlock()
	}()

	var mediaJSON, existingPath string
	err := t.b.db.QueryRow(`SELECT media_json, media_path FROM messages WHERE chat_jid = ? AND id = ?`, chatJID, msgID).Scan(&mediaJSON, &existingPath)
	if err != nil || mediaJSON == "" {
		return
	}
	if existingPath != "" {
		if _, stErr := os.Stat(existingPath); stErr == nil {
			t.b.emit(Event{Type: "media_ready", ChatJID: chatJID, MsgID: msgID, Path: existingPath})
			return
		}
	}

	var meta MediaMeta
	if json.Unmarshal([]byte(mediaJSON), &meta) != nil {
		return
	}

	var loc tg.InputFileLocationClass
	if meta.TgPhotoID != 0 {
		ref, _ := base64.StdEncoding.DecodeString(meta.TgPhotoRef)
		loc = &tg.InputPhotoFileLocation{
			ID:            meta.TgPhotoID,
			AccessHash:    meta.TgPhotoHash,
			FileReference: ref,
			ThumbSize:     firstNonEmpty(meta.TgPhotoThumb, "x"),
		}
	} else if meta.TgDocID != 0 {
		ref, _ := base64.StdEncoding.DecodeString(meta.TgDocRef)
		loc = &tg.InputDocumentFileLocation{
			ID:            meta.TgDocID,
			AccessHash:    meta.TgDocHash,
			FileReference: ref,
		}
	} else {
		return
	}

	safeChat := strings.NewReplacer(":", "_", "@", "_").Replace(chatJID)
	outPath := filepath.Join(t.b.mediaDir, safeChat+"_"+msgID+extForMedia(meta))

	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()

	dl := downloader.NewDownloader()
	if _, err := dl.Download(api, loc).ToPath(ctx, outPath); err != nil {
		_ = os.Remove(outPath)
		return
	}

	if (meta.Kind == "audio" || meta.Kind == "ptv" || meta.Kind == "video") && meta.DurationSec == 0 {
		if d := probeDurationSec(outPath); d > 0 {
			meta.DurationSec = d
			if updated, mErr := json.Marshal(meta); mErr == nil {
				_, _ = t.b.db.Exec(`UPDATE messages SET media_json = ? WHERE chat_jid = ? AND id = ?`, string(updated), chatJID, msgID)
			}
		}
	}

	_, _ = t.b.db.Exec(`UPDATE messages SET media_path = ? WHERE chat_jid = ? AND id = ?`, outPath, chatJID, msgID)
	t.b.emit(Event{Type: "media_ready", ChatJID: chatJID, MsgID: msgID, Path: outPath, DurationSec: meta.DurationSec})
}

func (t *TelegramManager) nextRandomID() int64 {
	return t.randID.Add(1) ^ rand.Int63()
}

func (t *TelegramManager) sendText(c Command) {
	t.mu.RLock()
	api := t.api
	selfID := t.selfID
	t.mu.RUnlock()
	if api == nil || strings.TrimSpace(c.Text) == "" {
		return
	}
	peer, _, ok := t.inputPeerFor(c.ChatJID)
	if !ok {
		t.b.emit(Event{Type: "error", Message: "Chat de Telegram no encontrado en caché"})
		return
	}

	req := &tg.MessagesSendMessageRequest{
		Peer:     peer,
		Message:  c.Text,
		RandomID: t.nextRandomID(),
	}
	var qSender, qText string
	if c.QuotedID != "" {
		if qid, err := strconv.Atoi(c.QuotedID); err == nil && qid > 0 {
			req.SetReplyTo(&tg.InputReplyToMessage{ReplyToMsgID: qid})
			_ = t.b.db.QueryRow(`SELECT sender_name, text FROM messages WHERE chat_jid = ? AND id = ?`, c.ChatJID, c.QuotedID).Scan(&qSender, &qText)
		}
	}

	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()

	upd, err := api.MessagesSendMessage(ctx, req)
	if err != nil {
		t.b.emit(Event{Type: "error", Message: "Error enviando mensaje a Telegram: " + err.Error()})
		return
	}

	msgID := extractSentMessageID(upd)
	if msgID == 0 {
		msgID = int(time.Now().Unix() & 0x7fffffff)
	}
	dto := MessageDTO{
		ID:           strconv.Itoa(msgID),
		ChatJID:      c.ChatJID,
		SenderJID:    fmt.Sprintf("tg:u:%d", selfID),
		SenderName:   "Tú",
		Text:         c.Text,
		Timestamp:    time.Now().Unix(),
		Outgoing:     true,
		Delivered:    true,
		QuotedID:     c.QuotedID,
		QuotedSender: qSender,
		QuotedText:   qText,
	}
	t.b.upsertMessage(dto, nil, false)
	t.b.emit(Event{Type: "message", ChatJID: c.ChatJID, Msg: &dto})
	t.b.emitChats()
}

func (t *TelegramManager) sendMedia(c Command) {
	t.mu.RLock()
	api := t.api
	selfID := t.selfID
	t.mu.RUnlock()
	if api == nil {
		t.b.emit(Event{Type: "error", Message: "Sin conexión a Telegram"})
		return
	}
	peer, _, ok := t.inputPeerFor(c.ChatJID)
	if !ok {
		return
	}
	info, err := os.Stat(c.Path)
	if err != nil {
		t.b.emit(Event{Type: "error", Message: "No se pudo leer el archivo: " + err.Error()})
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

	ctx, cancel := context.WithTimeout(context.Background(), 120*time.Second)
	defer cancel()

	upFile, err := uploader.NewUploader(api).FromPath(ctx, c.Path)
	if err != nil {
		t.b.emit(Event{Type: "error", Message: "Error subiendo archivo a Telegram: " + err.Error()})
		return
	}

	baseName := filepath.Base(c.Path)
	var inputMedia tg.InputMediaClass
	mimeStr := firstNonEmpty(mime.TypeByExtension(ext), "application/octet-stream")

	switch kind {
	case "image":
		inputMedia = &tg.InputMediaUploadedPhoto{File: upFile}
		mimeStr = "image/jpeg"
	case "audio":
		dur := c.DurationSec
		if dur == 0 {
			dur = probeDurationSec(c.Path)
		}
		if dur == 0 {
			dur = 1
		}
		mimeStr = "audio/ogg"
		inputMedia = &tg.InputMediaUploadedDocument{
			File:     upFile,
			MimeType: mimeStr,
			Attributes: []tg.DocumentAttributeClass{
				&tg.DocumentAttributeAudio{Voice: true, Duration: dur},
				&tg.DocumentAttributeFilename{FileName: baseName},
			},
		}
	case "video":
		dur := c.DurationSec
		if dur == 0 {
			dur = probeDurationSec(c.Path)
		}
		mimeStr = "video/mp4"
		inputMedia = &tg.InputMediaUploadedDocument{
			File:     upFile,
			MimeType: mimeStr,
			Attributes: []tg.DocumentAttributeClass{
				&tg.DocumentAttributeVideo{SupportsStreaming: true, Duration: float64(dur)},
				&tg.DocumentAttributeFilename{FileName: baseName},
			},
		}
	default:
		inputMedia = &tg.InputMediaUploadedDocument{
			File:     upFile,
			MimeType: mimeStr,
			Attributes: []tg.DocumentAttributeClass{
				&tg.DocumentAttributeFilename{FileName: baseName},
			},
		}
	}

	upd, err := api.MessagesSendMedia(ctx, &tg.MessagesSendMediaRequest{
		Peer:     peer,
		Media:    inputMedia,
		Message:  c.Caption,
		RandomID: t.nextRandomID(),
	})
	if err != nil {
		t.b.emit(Event{Type: "error", Message: "Error enviando adjunto a Telegram: " + err.Error()})
		return
	}

	msgID := extractSentMessageID(upd)
	if msgID == 0 {
		msgID = int(time.Now().Unix() & 0x7fffffff)
	}
	idStr := strconv.Itoa(msgID)
	meta := MediaMeta{
		Kind:        kind,
		Mime:        mimeStr,
		Filename:    baseName,
		DurationSec: c.DurationSec,
		SizeBytes:   info.Size(),
	}
	safeChat := strings.NewReplacer(":", "_", "@", "_").Replace(c.ChatJID)
	cachedPath := filepath.Join(t.b.mediaDir, safeChat+"_"+idStr+extForMedia(meta))
	if data, rErr := os.ReadFile(c.Path); rErr == nil {
		_ = os.WriteFile(cachedPath, data, 0o600)
	}

	dto := MessageDTO{
		ID:         idStr,
		ChatJID:    c.ChatJID,
		SenderJID:  fmt.Sprintf("tg:u:%d", selfID),
		SenderName: "Tú",
		Text:       c.Caption,
		Timestamp:  time.Now().Unix(),
		Outgoing:   true,
		Delivered:  true,
		Media: &MediaDTO{
			Kind:        kind,
			Mime:        mimeStr,
			Filename:    baseName,
			DurationSec: c.DurationSec,
			Path:        cachedPath,
			Downloaded:  true,
			SizeBytes:   info.Size(),
		},
	}
	t.b.upsertMessage(dto, &meta, false)
	t.b.emit(Event{Type: "message", ChatJID: c.ChatJID, Msg: &dto})
	t.b.emitChats()
}

func (t *TelegramManager) markRead(c Command) {
	_, _ = t.b.db.Exec(`UPDATE chats SET unread = 0 WHERE jid = ?`, c.ChatJID)
	_, _ = t.b.db.Exec(`UPDATE messages SET is_read = 1 WHERE chat_jid = ? AND outgoing = 0`, c.ChatJID)
	t.b.emitChats()

	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}
	peer, rec, ok := t.inputPeerFor(c.ChatJID)
	if !ok {
		return
	}
	maxID := 0
	for _, s := range c.MsgIDs {
		if n, err := strconv.Atoi(s); err == nil && n > maxID {
			maxID = n
		}
	}
	if maxID == 0 {
		var dbMax sql.NullInt64
		_ = t.b.db.QueryRow(`SELECT MAX(CAST(id AS INTEGER)) FROM messages WHERE chat_jid = ?`, c.ChatJID).Scan(&dbMax)
		if dbMax.Valid && dbMax.Int64 > 0 {
			maxID = int(dbMax.Int64)
		}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	if rec.PeerType == "ch" {
		_, _ = api.ChannelsReadHistory(ctx, &tg.ChannelsReadHistoryRequest{
			Channel: &tg.InputChannel{ChannelID: rec.PeerID, AccessHash: rec.AccessHash},
			MaxID:   maxID,
		})
	} else {
		_, _ = api.MessagesReadHistory(ctx, &tg.MessagesReadHistoryRequest{
			Peer:  peer,
			MaxID: maxID,
		})
	}
}

func (t *TelegramManager) react(c Command) {
	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}
	peer, _, ok := t.inputPeerFor(c.ChatJID)
	if !ok {
		return
	}
	msgID, err := strconv.Atoi(c.MsgID)
	if err != nil {
		return
	}
	var reactions []tg.ReactionClass
	if c.Emoji != "" {
		reactions = []tg.ReactionClass{&tg.ReactionEmoji{Emoticon: c.Emoji}}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	_, err = api.MessagesSendReaction(ctx, &tg.MessagesSendReactionRequest{
		Peer:     peer,
		MsgID:    msgID,
		Reaction: reactions,
	})
	if err == nil {
		if c.Emoji == "" {
			_, _ = t.b.db.Exec(`DELETE FROM reactions WHERE chat_jid = ? AND msg_id = ? AND sender_jid = 'me'`, c.ChatJID, c.MsgID)
		} else {
			_, _ = t.b.db.Exec(`INSERT OR REPLACE INTO reactions (chat_jid, msg_id, sender_jid, emoji, is_mine) VALUES (?, ?, 'me', ?, 1)`, c.ChatJID, c.MsgID, c.Emoji)
		}
		t.b.emitMessages(c.ChatJID, 80)
	}
}

func (t *TelegramManager) deleteMessage(c Command) {
	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}
	_, rec, ok := t.inputPeerFor(c.ChatJID)
	if !ok {
		return
	}
	msgID, err := strconv.Atoi(c.MsgID)
	if err != nil {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	if rec.PeerType == "ch" {
		_, err = api.ChannelsDeleteMessages(ctx, &tg.ChannelsDeleteMessagesRequest{
			Channel: &tg.InputChannel{ChannelID: rec.PeerID, AccessHash: rec.AccessHash},
			ID:      []int{msgID},
		})
	} else {
		_, err = api.MessagesDeleteMessages(ctx, &tg.MessagesDeleteMessagesRequest{
			Revoke: true,
			ID:     []int{msgID},
		})
	}
	if err == nil {
		_, _ = t.b.db.Exec(`DELETE FROM messages WHERE chat_jid = ? AND id = ?`, c.ChatJID, c.MsgID)
		t.b.emitMessages(c.ChatJID, 80)
		t.b.emitChats()
	}
}

func (t *TelegramManager) setTyping(c Command) {
	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}
	peer, _, ok := t.inputPeerFor(c.ChatJID)
	if !ok {
		return
	}
	var action tg.SendMessageActionClass = &tg.SendMessageCancelAction{}
	if c.State == "composing" {
		action = &tg.SendMessageTypingAction{}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	_, _ = api.MessagesSetTyping(ctx, &tg.MessagesSetTypingRequest{
		Peer:   peer,
		Action: action,
	})
}

func (t *TelegramManager) archive(c Command) {
	_, _ = t.b.db.Exec(`UPDATE chats SET is_archived = ? WHERE jid = ?`, boolToInt(c.Archived), c.ChatJID)
	t.b.emitChats()

	t.mu.RLock()
	api := t.api
	t.mu.RUnlock()
	if api == nil {
		return
	}
	peer, _, ok := t.inputPeerFor(c.ChatJID)
	if !ok {
		return
	}
	folderID := 0
	if c.Archived {
		folderID = 1
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	_, _ = api.FoldersEditPeerFolders(ctx, []tg.InputFolderPeer{
		{Peer: peer, FolderID: folderID},
	})
}

func extractSentMessageID(upd tg.UpdatesClass) int {
	switch u := upd.(type) {
	case *tg.UpdateShortSentMessage:
		return u.ID
	case *tg.Updates:
		for _, inner := range u.Updates {
			switch iu := inner.(type) {
			case *tg.UpdateMessageID:
				return iu.ID
			case *tg.UpdateNewMessage:
				if m, ok := iu.Message.(*tg.Message); ok {
					return m.ID
				}
			case *tg.UpdateNewChannelMessage:
				if m, ok := iu.Message.(*tg.Message); ok {
					return m.ID
				}
			}
		}
	case *tg.UpdatesCombined:
		for _, inner := range u.Updates {
			if iu, ok := inner.(*tg.UpdateMessageID); ok {
				return iu.ID
			}
		}
	}
	return 0
}
