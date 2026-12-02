package bridge

import (
	"context"
	"encoding/json"
	"errors"
	"strings"
	"time"

	"github.com/discobox-ai/discobox/cli/desktopbridge/internal/wire"
)

func (b *Bridge) rotateToken(ctx context.Context, req wire.Request) (wire.Response, error) {
	if ValidID(req.ProjectID) != nil || ValidID(req.SecretID) != nil {
		return wire.Response{}, errors.New("choose a credential on a connected computer")
	}
	var input struct {
		Value     string     `json:"value"`
		ExpiresAt *time.Time `json:"expiresAt"`
	}
	if json.Unmarshal(req.Payload, &input) != nil || strings.TrimSpace(input.Value) == "" {
		return wire.Response{}, errors.New("enter the replacement token and a valid expiry if supplied")
	}
	if input.ExpiresAt != nil && !input.ExpiresAt.After(time.Now()) {
		return wire.Response{}, errors.New("the replacement token expiry must be in the future")
	}
	body := map[string]any{"value": input.Value, "via": "entered"}
	if input.ExpiresAt != nil {
		body["expiresAt"] = input.ExpiresAt
	}
	payload, err := json.Marshal(body)
	if err != nil {
		return wire.Response{}, errors.New("could not prepare the replacement token")
	}
	result, err := b.Call(ctx, "POST", "/projects/"+req.ProjectID+"/secrets/"+req.SecretID+"/refresh", payload)
	if err != nil {
		return wire.Response{}, errors.New("token rotation could not be confirmed; check the credential before retrying")
	}
	// A server or proxy can echo request content. Only return the status after
	// verifying the receipt, never the upstream body (including on failure).
	var receipt struct{ ID, Type string }
	if result.Status >= 200 && result.Status < 300 {
		if json.Unmarshal(result.Body, &receipt) != nil || receipt.ID != req.SecretID || receipt.Type != "token" {
			return wire.Response{}, errors.New("the server did not confirm the rotated credential; check it before retrying")
		}
	}
	result.Body = nil
	return result, nil
}
