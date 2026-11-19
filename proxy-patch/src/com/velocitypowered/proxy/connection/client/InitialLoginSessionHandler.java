/* METEUS: Velocity (GPLv3) class, decompiled from velocity.jar 4.1.1 and changed as marked. */
package com.velocitypowered.proxy.connection.client;

import com.google.common.base.Preconditions;
import com.google.common.net.UrlEscapers;
import com.google.common.primitives.Longs;
import com.velocitypowered.api.event.connection.PreLoginEvent;
import com.velocitypowered.api.event.connection.PreLoginEvent.PreLoginComponentResult;
import com.velocitypowered.api.network.ProtocolVersion;
import com.velocitypowered.api.proxy.crypto.IdentifiedKey;
import com.velocitypowered.api.proxy.crypto.IdentifiedKey.Revision;
import com.velocitypowered.api.util.GameProfile;
import com.velocitypowered.proxy.VelocityServer;
import com.velocitypowered.proxy.connection.MinecraftConnection;
import com.velocitypowered.proxy.connection.MinecraftSessionHandler;
import com.velocitypowered.proxy.connection.VelocityConstants;
import com.velocitypowered.proxy.crypto.EncryptionUtils;
import com.velocitypowered.proxy.crypto.IdentifiedKeyImpl;
import com.velocitypowered.proxy.protocol.StateRegistry;
import com.velocitypowered.proxy.protocol.netty.MinecraftDecoder;
import com.velocitypowered.proxy.protocol.packet.EncryptionRequestPacket;
import com.velocitypowered.proxy.protocol.packet.EncryptionResponsePacket;
import com.velocitypowered.proxy.protocol.packet.LoginPluginResponsePacket;
import com.velocitypowered.proxy.protocol.packet.ServerLoginPacket;
import com.velocitypowered.proxy.util.VelocityProperties;
import io.netty.buffer.ByteBuf;
import java.lang.reflect.Field;
import java.net.InetSocketAddress;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse.BodyHandlers;
import java.security.GeneralSecurityException;
import java.security.KeyPair;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Arrays;
import java.util.Optional;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;

public class InitialLoginSessionHandler implements MinecraftSessionHandler {
   private static final Logger logger = LogManager.getLogger(InitialLoginSessionHandler.class);
   private static final SecureRandom SECURE_RANDOM = new SecureRandom();
   private static final String MOJANG_HASJOINED_URL = System.getProperty("mojang.sessionserver", "https://sessionserver.mojang.com/session/minecraft/hasJoined")
      .concat("?username=%s&serverId=%s");
   // METEUS start - test-only offline encryption switch (loopback + offline mode only)
   private static final boolean METEUS_TEST_ENCRYPT = Boolean.getBoolean("meteus.proxy.test.encrypt");
   private static final Field SHOULD_AUTHENTICATE_FIELD = findShouldAuthenticateField();
   private boolean meteusOfflineEncrypted;

   private static Field findShouldAuthenticateField() {
      try {
         Field f = EncryptionRequestPacket.class.getDeclaredField("shouldAuthenticate");
         f.setAccessible(true);
         return f;
      } catch (ReflectiveOperationException e) {
         return null;
      }
   }

   private boolean meteusCanTestEncrypt() {
      return METEUS_TEST_ENCRYPT
         && !this.server.getConfiguration().isOnlineMode()
         && this.server.getConfiguration().getBind().getAddress().isLoopbackAddress();
   }
   // METEUS end

   private final VelocityServer server;
   private final MinecraftConnection mcConnection;
   private final LoginInboundConnection inbound;
   private ServerLoginPacket login;
   private byte[] verify = VelocityConstants.EMPTY_BYTE_ARRAY;
   private InitialLoginSessionHandler.LoginState currentState = InitialLoginSessionHandler.LoginState.LOGIN_PACKET_EXPECTED;
   private final boolean forceKeyAuthentication;

   InitialLoginSessionHandler(VelocityServer server, MinecraftConnection mcConnection, LoginInboundConnection inbound) {
      this.server = (VelocityServer)Preconditions.checkNotNull(server, "server");
      this.mcConnection = (MinecraftConnection)Preconditions.checkNotNull(mcConnection, "mcConnection");
      this.inbound = (LoginInboundConnection)Preconditions.checkNotNull(inbound, "inbound");
      this.forceKeyAuthentication = VelocityProperties.readBoolean("auth.forceSecureProfiles", server.getConfiguration().isForceKeyAuthentication());
   }

   public boolean handle(ServerLoginPacket packet) {
      this.assertState(InitialLoginSessionHandler.LoginState.LOGIN_PACKET_EXPECTED);
      this.currentState = InitialLoginSessionHandler.LoginState.LOGIN_PACKET_RECEIVED;
      IdentifiedKey playerKey = packet.getPlayerKey();
      if (playerKey != null) {
         if (playerKey.hasExpired()) {
            this.inbound.disconnect(Component.translatable("multiplayer.disconnect.invalid_public_key_signature"));
            return true;
         }

         boolean isKeyValid;
         if (playerKey.getKeyRevision() == Revision.LINKED_V2 && playerKey instanceof IdentifiedKeyImpl keyImpl) {
            isKeyValid = keyImpl.internalAddHolder(packet.getHolderUuid());
         } else {
            isKeyValid = playerKey.isSignatureValid();
         }

         if (!isKeyValid) {
            this.inbound.disconnect(Component.translatable("multiplayer.disconnect.invalid_public_key"));
            return true;
         }
      } else if (this.mcConnection.getProtocolVersion().noLessThan(ProtocolVersion.MINECRAFT_1_19)
         && this.forceKeyAuthentication
         && this.mcConnection.getProtocolVersion().lessThan(ProtocolVersion.MINECRAFT_1_19_3)) {
         this.inbound.disconnect(Component.translatable("multiplayer.disconnect.missing_public_key"));
         return true;
      }

      this.inbound.setPlayerKey(playerKey);
      this.login = packet;
      PreLoginEvent event = new PreLoginEvent(this.inbound, this.login.getUsername(), this.login.getHolderUuid());
      this.server
         .getEventManager()
         .fire(event)
         .thenRunAsync(
            () -> {
               if (!this.mcConnection.isClosed()) {
                  PreLoginComponentResult result = event.getResult();
                  Optional<Component> disconnectReason = result.getReasonComponent();
                  if (disconnectReason.isPresent()) {
                     this.inbound.disconnect(disconnectReason.get());
                  } else {
                     this.inbound
                        .loginEventFired(
                           () -> {
                              if (!this.mcConnection.isClosed()) {
                                 this.mcConnection
                                    .eventLoop()
                                    .execute(
                                       () -> {
                                          if (result.isForceOfflineMode() || !this.server.getConfiguration().isOnlineMode() && !result.isOnlineModeAllowed()) {
                                             // METEUS start - exercise the live encryption path on the loopback test profile
                                             if (this.meteusCanTestEncrypt()) {
                                                this.meteusOfflineEncrypted = true;
                                                EncryptionRequestPacket request = this.generateEncryptionRequest();
                                                if (SHOULD_AUTHENTICATE_FIELD != null) {
                                                   try {
                                                      SHOULD_AUTHENTICATE_FIELD.setBoolean(request, false);
                                                   } catch (IllegalAccessException ignored) {
                                                   }
                                                }
                                                this.verify = Arrays.copyOf(request.getVerifyToken(), 4);
                                                this.mcConnection.write(request);
                                                this.currentState = InitialLoginSessionHandler.LoginState.ENCRYPTION_REQUEST_SENT;
                                                return;
                                             }
                                             // METEUS end
                                             this.mcConnection
                                                .setActiveSessionHandler(
                                                   StateRegistry.LOGIN,
                                                   new AuthSessionHandler(
                                                      this.server, this.inbound, GameProfile.forOfflinePlayer(this.login.getUsername()), false, null
                                                   )
                                                );
                                          } else {
                                             EncryptionRequestPacket request = this.generateEncryptionRequest();
                                             this.verify = Arrays.copyOf(request.getVerifyToken(), 4);
                                             this.mcConnection.write(request);
                                             this.currentState = InitialLoginSessionHandler.LoginState.ENCRYPTION_REQUEST_SENT;
                                          }
                                       }
                                    );
                              }
                           }
                        );
                  }
               }
            },
            this.mcConnection.eventLoop()
         )
         .exceptionally(ex -> {
            logger.error("Exception in pre-login stage", ex);
            return null;
         });
      return true;
   }

   public boolean handle(LoginPluginResponsePacket packet) {
      this.inbound.handleLoginPluginResponse(packet);
      return true;
   }

   public boolean handle(EncryptionResponsePacket packet) {
      this.assertState(InitialLoginSessionHandler.LoginState.ENCRYPTION_REQUEST_SENT);
      this.currentState = InitialLoginSessionHandler.LoginState.ENCRYPTION_RESPONSE_RECEIVED;
      ServerLoginPacket login = this.login;
      if (login == null) {
         throw new IllegalStateException("No ServerLogin packet received yet.");
      }

      if (this.verify.length == 0) {
         throw new IllegalStateException("No EncryptionRequest packet sent yet.");
      }

      try {
         KeyPair serverKeyPair = this.server.getServerKeyPair();
         if (this.inbound.getIdentifiedKey() != null) {
            IdentifiedKey playerKey = this.inbound.getIdentifiedKey();
            if (!playerKey.verifyDataSignature(packet.getVerifyToken(), new byte[][]{this.verify, Longs.toByteArray(packet.getSalt())})) {
               throw new IllegalStateException("Invalid client public signature.");
            }
         } else {
            byte[] decryptedVerifyToken = EncryptionUtils.decryptRsa(serverKeyPair, packet.getVerifyToken());
            if (!MessageDigest.isEqual(this.verify, decryptedVerifyToken)) {
               throw new IllegalStateException("Unable to successfully decrypt the verification token.");
            }
         }

         byte[] decryptedSharedSecret = EncryptionUtils.decryptRsa(serverKeyPair, packet.getSharedSecret());
         this.mcConnection.enableEncryption(decryptedSharedSecret);
         // METEUS start - offline encrypted test login skips Mojang hasJoined
         if (this.meteusOfflineEncrypted) {
            this.mcConnection
               .setActiveSessionHandler(
                  StateRegistry.LOGIN,
                  new AuthSessionHandler(this.server, this.inbound, GameProfile.forOfflinePlayer(login.getUsername()), false, null)
               );
            return true;
         }
         // METEUS end
         String serverId = EncryptionUtils.generateServerId(decryptedSharedSecret, serverKeyPair.getPublic());
         String playerIp = ((InetSocketAddress)this.mcConnection.getRemoteAddress()).getHostString();
         String url = String.format(MOJANG_HASJOINED_URL, UrlEscapers.urlFormParameterEscaper().escape(login.getUsername()), serverId);
         if (this.server.getConfiguration().shouldPreventClientProxyConnections()) {
            url = url + "&ip=" + UrlEscapers.urlFormParameterEscaper().escape(playerIp);
         }

         HttpRequest httpRequest = HttpRequest.newBuilder()
            .setHeader("User-Agent", this.server.getVersion().getName() + "/" + this.server.getVersion().getVersion())
            .uri(URI.create(url))
            .build();
         HttpClient httpClient = this.server.createHttpClient();
         httpClient.sendAsync(httpRequest, BodyHandlers.ofString())
            .whenCompleteAsync(
               (response, throwable) -> {
                  if (!this.mcConnection.isClosed()) {
                     if (throwable != null) {
                        logger.error("Unable to authenticate player", throwable);
                        this.inbound.disconnect(Component.translatable("multiplayer.disconnect.authservers_down"));
                     } else {
                        if (response.statusCode() == 200) {
                           GameProfile profile = (GameProfile)VelocityServer.GENERAL_GSON.fromJson(response.body(), GameProfile.class);
                           if (this.inbound.getIdentifiedKey() != null
                              && this.inbound.getIdentifiedKey().getKeyRevision() == Revision.LINKED_V2
                              && this.inbound.getIdentifiedKey() instanceof IdentifiedKeyImpl key
                              && !key.internalAddHolder(profile.getId())) {
                              this.inbound.disconnect(Component.translatable("multiplayer.disconnect.invalid_public_key"));
                           }

                           this.mcConnection
                              .setActiveSessionHandler(StateRegistry.LOGIN, new AuthSessionHandler(this.server, this.inbound, profile, true, serverId));
                        } else if (response.statusCode() == 204) {
                           this.inbound.disconnect(Component.translatable("velocity.error.online-mode-only", NamedTextColor.RED));
                        } else {
                           logger.error(
                              "Got an unexpected error code {} whilst contacting Mojang to log in {} ({})",
                              response.statusCode(),
                              login.getUsername(),
                              playerIp
                           );
                           this.inbound.disconnect(Component.translatable("multiplayer.disconnect.authservers_down"));
                        }
                     }
                  }
               },
               this.mcConnection.eventLoop()
            )
            .whenComplete((ignored, throwable) -> httpClient.close());
      } catch (GeneralSecurityException e) {
         logger.error("Unable to enable encryption", e);
         this.mcConnection.close(true);
      }

      return true;
   }

   private EncryptionRequestPacket generateEncryptionRequest() {
      byte[] verify = new byte[4];
      SECURE_RANDOM.nextBytes(verify);
      EncryptionRequestPacket request = new EncryptionRequestPacket();
      request.setPublicKey(this.server.getServerKeyPair().getPublic().getEncoded());
      request.setVerifyToken(verify);
      return request;
   }

   public void handleUnknown(ByteBuf buf) {
      this.mcConnection.close(true);
   }

   public void disconnected() {
      this.inbound.cleanup();
   }

   private void assertState(InitialLoginSessionHandler.LoginState expectedState) {
      if (this.currentState != expectedState) {
         if (MinecraftDecoder.DEBUG) {
            logger.error("{} Received an unexpected packet requiring state {}, but we are in {}", this.inbound, expectedState, this.currentState);
         }

         this.mcConnection.close(true);
      }
   }

   private enum LoginState {
      LOGIN_PACKET_EXPECTED,
      LOGIN_PACKET_RECEIVED,
      ENCRYPTION_REQUEST_SENT,
      ENCRYPTION_RESPONSE_RECEIVED;
   }
}
