package bridge

import (
	"encoding/json"
	"errors"
	"net/http"
	"strings"
	"testing"

	"github.com/discobox-ai/discobox/cli/desktopbridge/internal/wire"
)

func TestRotateToken(t *testing.T) {
	const replacement = "fixture-only-token"
	for _, mode := range []string{"rotate", "expiry", "wrong-receipt", "refused", "lost-response", "no-permission", "empty", "expired", "bad-id"} {
		t.Run(mode, func(t *testing.T) {
			b, _ := New("http://fixture")
			b.allowManage = mode != "no-permission"
			writes := 0
			b.client.Transport = fakeTransport(func(r *http.Request) (*http.Response, error) {
				writes++
				if r.Method != "POST" || r.URL.Path != "/projects/p/secrets/s/refresh" {
					t.Fatal("unexpected rotation route")
				}
				var fields map[string]string
				if err := json.NewDecoder(r.Body).Decode(&fields); err != nil {
					t.Fatal(err)
				}
				if mode == "expiry" {
					if fields["expiresAt"] != "2099-01-01T00:00:00Z" {
						t.Fatal("missing replacement expiry")
					}
					delete(fields, "expiresAt")
				}
				if len(fields) != 2 || fields["value"] != replacement || fields["via"] != "entered" {
					t.Fatal("unexpected rotation payload")
				}
				switch mode {
				case "wrong-receipt":
					return reply(`{"id":"other","type":"token"}`), nil
				case "refused":
					res := reply(replacement)
					res.StatusCode = http.StatusBadRequest
					return res, nil
				case "lost-response":
					return nil, errors.New(replacement)
				}
				return reply(`{"id":"s","type":"token","unexpected":"fixture-only-token"}`), nil
			})
			input := map[string]any{"value": replacement, "routes": []string{"ignored"}, "requestId": "ignored", "via": "command"}
			id := "s"
			switch mode {
			case "empty":
				input["value"] = "   "
			case "expired":
				input["expiresAt"] = "2000-01-01T00:00:00Z"
			case "expiry":
				input["expiresAt"] = "2099-01-01T00:00:00Z"
			case "bad-id":
				id = "../s"
			}
			body, _ := json.Marshal(input)
			result, err := b.execute(t.Context(), wire.Request{Operation: "rotateToken", ProjectID: "p", SecretID: id, Payload: body})
			if len(result.Body) != 0 || (err != nil && strings.Contains(err.Error(), replacement)) {
				t.Fatal("rotation echoed confidential content")
			}
			switch mode {
			case "rotate", "expiry":
				if writes != 1 || err != nil || result.Status != 200 {
					t.Fatal("rotation failed")
				}
			case "refused":
				if writes != 1 || result.Status != http.StatusBadRequest {
					t.Fatal("missing rejection")
				}
			case "wrong-receipt", "lost-response":
				if writes != 1 || err == nil {
					t.Fatal("unconfirmed write was accepted or replayed")
				}
			default:
				if writes != 0 || err == nil {
					t.Fatal("invalid write was sent")
				}
			}
		})
	}
}
