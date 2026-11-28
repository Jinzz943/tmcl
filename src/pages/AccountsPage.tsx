import { useState } from "react";
import {
  Check,
  KeyRound,
  Plus,
  ShieldCheck,
  Trash2,
  UserPlus,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

interface AccountsPageProps {
  accounts: string[];
  activePlayer: string;
  onSelectPlayer: (name: string) => void;
  onAddAccount: (name: string) => void;
  onRemoveAccount: (name: string) => void;
}

export function AccountsPage({
  accounts,
  activePlayer,
  onSelectPlayer,
  onAddAccount,
  onRemoveAccount,
}: AccountsPageProps) {
  const [newPlayer, setNewPlayer] = useState("");

  function handleAdd(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = newPlayer.trim();
    if (!trimmed) return;
    onAddAccount(trimmed);
    setNewPlayer("");
  }

  return (
    <div className="grid grid-cols-1 gap-6 lg:grid-cols-5">
      {/* Offline Accounts List */}
      <Card className="lg:col-span-3">
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <ShieldCheck className="size-4 text-primary" />
            离线玩家账号
          </CardTitle>
          <CardDescription>
            管理本地离线角色档案，启动游戏时将使用当前选中的玩家名称。
          </CardDescription>
        </CardHeader>

        <CardContent className="space-y-4">
          <form onSubmit={handleAdd} className="flex gap-2">
            <div className="flex-1">
              <Label htmlFor="new-offline-player" className="sr-only">
                新增离线玩家名
              </Label>
              <Input
                id="new-offline-player"
                value={newPlayer}
                onChange={(e) => setNewPlayer(e.target.value)}
                placeholder="输入新的玩家名，例如 Alex、Builder..."
                maxLength={24}
              />
            </div>
            <Button type="submit" disabled={!newPlayer.trim()}>
              <UserPlus className="size-4" />
              添加角色
            </Button>
          </form>

          <div className="space-y-2">
            {accounts.map((name) => {
              const active = name === activePlayer;
              return (
                <div
                  key={name}
                  className={cn(
                    "flex items-center justify-between gap-3 rounded-lg border p-3 transition",
                    active
                      ? "border-primary/50 bg-primary/5 ring-1 ring-primary/20"
                      : "hover:bg-accent/40",
                  )}
                >
                  <button
                    type="button"
                    onClick={() => onSelectPlayer(name)}
                    className="flex flex-1 items-center gap-3 text-left cursor-pointer"
                  >
                    <Avatar className="size-9 rounded-lg">
                      <AvatarFallback className="rounded-lg bg-primary/15 font-semibold text-primary">
                        {name[0]?.toUpperCase() ?? "P"}
                      </AvatarFallback>
                    </Avatar>
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="text-sm font-semibold">{name}</span>
                        {active && (
                          <Badge className="h-5 gap-1 px-1.5 text-[10px]">
                            <Check className="size-3" />
                            当前使用
                          </Badge>
                        )}
                      </div>
                      <p className="text-xs text-muted-foreground">
                        离线模式角色
                      </p>
                    </div>
                  </button>

                  {accounts.length > 1 && (
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      className="text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                      onClick={() => onRemoveAccount(name)}
                      aria-label={`移除账号 ${name}`}
                    >
                      <Trash2 className="size-4" />
                    </Button>
                  )}
                </div>
              );
            })}
          </div>
        </CardContent>
      </Card>

      {/* Microsoft OAuth Placeholder */}
      <Card className="lg:col-span-2">
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <KeyRound className="size-4 text-sky-500" />
            Microsoft 正版认证
          </CardTitle>
          <CardDescription>
            通过 OAuth 2.0 Device Code 流程登录你的 Minecraft 正版账号。
          </CardDescription>
        </CardHeader>

        <CardContent className="space-y-4">
          <Alert>
            <KeyRound className="size-4" />
            <AlertTitle>认证模块预留接口</AlertTitle>
            <AlertDescription>
              后端已引入{" "}
              <code className="font-mono text-foreground">lighty-launcher</code>{" "}
              认证能力，后续配置 Azure App Client ID
              后即可一键接入正版皮肤、UUID 与正版服务器联机。
            </AlertDescription>
          </Alert>

          <Button variant="outline" className="w-full" disabled>
            <Plus className="size-4" />
            绑定 Microsoft 账号（即将支持）
          </Button>
        </CardContent>
      </Card>
    </div>
  );
}
